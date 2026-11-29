package nofmalint_test

import (
	"bytes"
	"encoding/json"
	"fmt"
	"go/ast"
	"go/build"
	"go/importer"
	"go/parser"
	"go/token"
	"go/types"
	"io"
	"io/fs"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

func ensureGoRoot(t *testing.T) {
	t.Helper()
	if build.Default.GOROOT != "" {
		return
	}
	out, err := exec.Command("go", "env", "GOROOT").Output()
	if err != nil {
		return
	}
	goroot := strings.TrimSpace(string(out))
	if goroot == "" {
		return
	}
	prev := build.Default.GOROOT
	build.Default.GOROOT = goroot
	t.Cleanup(func() {
		build.Default.GOROOT = prev
	})
	t.Setenv("GOROOT", goroot)
}

// buildExportMap invokes `go list -export -deps -json ./...` from moduleRoot so
// go/importer.ForCompiler can resolve every stdlib and third-party dependency
// (including github.com/mjonss/crmath) with strict typechecking and zero
// third-party linter dependencies.
func buildExportMap(t *testing.T, moduleRoot string) map[string]string {
	t.Helper()
	cmd := exec.Command("go", "list", "-export", "-deps", "-json", "./...")
	cmd.Dir = moduleRoot
	out, err := cmd.Output()
	if err != nil {
		t.Fatalf("go list -export -deps -json ./...: %v", err)
	}
	exports := make(map[string]string)
	dec := json.NewDecoder(bytes.NewReader(out))
	for {
		var pkg struct {
			ImportPath string
			Export     string
		}
		if err := dec.Decode(&pkg); err != nil {
			if err == io.EOF {
				break
			}
			t.Fatalf("decode go list json: %v", err)
		}
		if pkg.ImportPath != "" && pkg.Export != "" {
			exports[pkg.ImportPath] = pkg.Export
		}
	}
	return exports
}

func makeImporter(fset *token.FileSet, exports map[string]string) types.Importer {
	return importer.ForCompiler(fset, "gc", func(path string) (io.ReadCloser, error) {
		if exp, ok := exports[path]; ok {
			return os.Open(exp)
		}
		return nil, fmt.Errorf("export data not found for import %q", path)
	})
}

// checkNoUnintendedFMA verifies that every runtime (non-constant) float64
// multiplication (* or *=) is immediately enclosed in an explicit float64(...)
// conversion. Per the Go language spec ("Floating-point operators"), the
// compiler may contract multiplications with additions/subtractions even across
// statements or inlined calls unless guarded by an explicit float64(...)
// rounding barrier.
func checkNoUnintendedFMA(fset *token.FileSet, files []*ast.File, info *types.Info) []string {
	isFloat64 := func(e ast.Expr) bool {
		tv, ok := info.Types[e]
		if !ok || tv.Type == nil {
			return false
		}
		b, ok := tv.Type.Underlying().(*types.Basic)
		return ok && (b.Kind() == types.Float64 || b.Kind() == types.UntypedFloat)
	}

	isFloat64Conv := func(c *ast.CallExpr) bool {
		if len(c.Args) != 1 {
			return false
		}
		id, ok := c.Fun.(*ast.Ident)
		if !ok || id.Name != "float64" {
			return false
		}
		tv, ok := info.Types[c]
		if !ok || tv.Type == nil {
			return false
		}
		b, ok := tv.Type.Underlying().(*types.Basic)
		return ok && b.Kind() == types.Float64
	}

	var violations []string
	for _, f := range files {
		var stack []ast.Node
		ast.Inspect(f, func(n ast.Node) bool {
			if n == nil {
				stack = stack[:len(stack)-1]
				return false
			}
			switch node := n.(type) {
			case *ast.AssignStmt:
				if node.Tok == token.MUL_ASSIGN && len(node.Lhs) == 1 && isFloat64(node.Lhs[0]) {
					violations = append(violations, fmt.Sprintf("unguarded float64 *= (FMA-contractable across statements) at %s", fset.Position(node.Pos())))
				}
			case *ast.BinaryExpr:
				if node.Op == token.MUL && isFloat64(node) {
					if tv, ok := info.Types[node]; ok && tv.Value != nil {
						break
					}
					guarded := false
					for i := len(stack) - 1; i >= 0; i-- {
						switch p := stack[i].(type) {
						case *ast.ParenExpr:
							continue
						case *ast.UnaryExpr:
							if p.Op == token.ADD || p.Op == token.SUB {
								continue
							}
						case *ast.CallExpr:
							if isFloat64Conv(p) {
								guarded = true
							}
						}
						break
					}
					if !guarded {
						violations = append(violations, fmt.Sprintf("unguarded float64 multiplication (must wrap in float64(...)) at %s", fset.Position(node.Pos())))
					}
				}
			}
			stack = append(stack, n)
			return true
		})
	}
	return violations
}

// TestNoUnintendedFMAContraction scans all non-test Go source files in tidb-geo
// with strict typechecking (including third-party imports like crmath) and
// rejects any runtime float64 multiplication not wrapped in float64(...).
func TestNoUnintendedFMAContraction(t *testing.T) {
	ensureGoRoot(t)

	root := filepath.Join("..", "..")
	if _, err := os.Stat(filepath.Join(root, "go.mod")); err != nil {
		t.Fatalf("expected go.mod at module root %q: %v", root, err)
	}

	exports := buildExportMap(t, root)

	pkgDirs := make(map[string][]string)
	err := filepath.WalkDir(root, func(path string, d fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		if d.IsDir() {
			name := d.Name()
			if name == ".git" || name == "rust" || name == "testdata" || name == "vendor" {
				return filepath.SkipDir
			}
			return nil
		}
		name := d.Name()
		if strings.HasPrefix(name, ".") || !strings.HasSuffix(name, ".go") || strings.HasSuffix(name, "_test.go") {
			return nil
		}
		dir := filepath.Dir(path)
		pkgDirs[dir] = append(pkgDirs[dir], path)
		return nil
	})
	if err != nil {
		t.Fatalf("walk: %v", err)
	}

	var checkedFiles, violations int
	for dir, paths := range pkgDirs {
		fset := token.NewFileSet()
		var files []*ast.File
		for _, p := range paths {
			f, err := parser.ParseFile(fset, p, nil, 0)
			if err != nil {
				t.Fatalf("parse %s: %v", p, err)
			}
			files = append(files, f)
			checkedFiles++
		}

		info := &types.Info{
			Types: make(map[ast.Expr]types.TypeAndValue),
		}
		cfg := types.Config{
			Importer: makeImporter(fset, exports),
		}
		if _, err := cfg.Check(filepath.Base(dir), fset, files, info); err != nil {
			t.Fatalf("typecheck %s: %v", dir, err)
		}

		for _, v := range checkNoUnintendedFMA(fset, files, info) {
			t.Error(v)
			violations++
		}
	}
	if checkedFiles == 0 {
		t.Fatal("checked 0 production files")
	}
	if violations == 0 {
		t.Logf("checked %d production Go files across %d packages: 0 unguarded float64 multiplications", checkedFiles, len(pkgDirs))
	}
}

// TestFMALintCatchesViolations verifies that checkNoUnintendedFMA catches
// direct mul+add, cross-statement mul+add, +=/-=, *=, and unguarded products
// built from third-party crmath outputs.
func TestFMALintCatchesViolations(t *testing.T) {
	ensureGoRoot(t)
	root := filepath.Join("..", "..")
	exports := buildExportMap(t, root)

	badCases := []struct {
		name string
		src  string
	}{
		{"direct_mul_add", `package p; func f(a, b, c float64) float64 { return a*b + c }`},
		{"cross_stmt_mul", `package p; func f(a, b, c float64) float64 { p := a * b; return p + c }`},
		{"add_assign_mul", `package p; func f(a, b, c float64) float64 { c += a * b; return c }`},
		{"sub_assign_mul", `package p; func f(a, b, c float64) float64 { c -= a * b; return c }`},
		{"mul_assign", `package p; func f(a, b, c float64) float64 { a *= b; return a + c }`},
		{"crmath_return_mul", `package p; import "github.com/mjonss/crmath"; func f(x float64) float64 { s := crmath.Sin(x); return s*s + 1.0 }`},
	}
	for _, tc := range badCases {
		fset := token.NewFileSet()
		f, err := parser.ParseFile(fset, tc.name+".go", tc.src, 0)
		if err != nil {
			t.Fatalf("%s parse: %v", tc.name, err)
		}
		info := &types.Info{Types: make(map[ast.Expr]types.TypeAndValue)}
		cfg := types.Config{Importer: makeImporter(fset, exports)}
		if _, err := cfg.Check("p", fset, []*ast.File{f}, info); err != nil {
			t.Fatalf("%s typecheck: %v", tc.name, err)
		}
		if v := checkNoUnintendedFMA(fset, []*ast.File{f}, info); len(v) == 0 {
			t.Errorf("%s: expected violation, got 0", tc.name)
		}
	}

	goodSrc := `package p
import (
	"math"
	"github.com/mjonss/crmath"
)
func ok(x, c float64) float64 {
	const k = 2.0 * math.Pi
	s := crmath.Sin(x)
	s2 := float64(s * s)
	c += float64(s2 * k)
	return float64(s2*k) + c
}
`
	fset := token.NewFileSet()
	f, err := parser.ParseFile(fset, "good.go", goodSrc, 0)
	if err != nil {
		t.Fatalf("good parse: %v", err)
	}
	info := &types.Info{Types: make(map[ast.Expr]types.TypeAndValue)}
	cfg := types.Config{Importer: makeImporter(fset, exports)}
	if _, err := cfg.Check("p", fset, []*ast.File{f}, info); err != nil {
		t.Fatalf("good typecheck: %v", err)
	}
	if v := checkNoUnintendedFMA(fset, []*ast.File{f}, info); len(v) != 0 {
		t.Errorf("good code reported unexpected violations: %v", v)
	}
}
