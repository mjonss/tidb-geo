package nofmalint_test

import (
	"go/ast"
	"go/build"
	"go/importer"
	"go/parser"
	"go/token"
	"go/types"
	"io/fs"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

// TestNoUnintendedFMAContraction scans all non-test Go source files in tidb-geo
// and rejects any float64 multiplication directly feeding an addition or
// subtraction without an explicit float64(...) rounding barrier.
func TestNoUnintendedFMAContraction(t *testing.T) {
	if build.Default.GOROOT == "" {
		if out, err := exec.Command("go", "env", "GOROOT").Output(); err == nil {
			if goroot := strings.TrimSpace(string(out)); goroot != "" {
				build.Default.GOROOT = goroot
				t.Setenv("GOROOT", goroot)
			}
		}
	}

	root := filepath.Join("..", "..")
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
			Importer: importer.Default(),
			Error:    func(error) {}, // allow checking even if third-party imports aren't in source importer
		}
		_, _ = cfg.Check(filepath.Base(dir), fset, files, info)

		unwrapParens := func(e ast.Expr) ast.Expr {
			for {
				if p, ok := e.(*ast.ParenExpr); ok {
					e = p.X
					continue
				}
				return e
			}
		}

		isFloat64 := func(e ast.Expr) bool {
			tv, ok := info.Types[e]
			if !ok || tv.Type == nil {
				return false
			}
			b, ok := tv.Type.Underlying().(*types.Basic)
			return ok && (b.Kind() == types.Float64 || b.Kind() == types.UntypedFloat)
		}

		isUnguardedMul := func(e ast.Expr) bool {
			e = unwrapParens(e)
			if u, ok := e.(*ast.UnaryExpr); ok && (u.Op == token.SUB || u.Op == token.ADD) {
				e = unwrapParens(u.X)
			}
			bin, ok := e.(*ast.BinaryExpr)
			if !ok || bin.Op != token.MUL {
				return false
			}
			if tv, ok := info.Types[bin]; ok && tv.Value != nil {
				return false
			}
			return isFloat64(bin)
		}

		for _, f := range files {
			ast.Inspect(f, func(n ast.Node) bool {
				bin, ok := n.(*ast.BinaryExpr)
				if !ok {
					return true
				}
				if bin.Op != token.ADD && bin.Op != token.SUB {
					return true
				}
				if !isFloat64(bin) {
					return true
				}
				if isUnguardedMul(bin.X) || isUnguardedMul(bin.Y) {
					t.Errorf("unguarded float64 mul+add/sub (FMA-contractable) at %s", fset.Position(bin.Pos()))
					violations++
				}
				return true
			})
		}
	}
	if checkedFiles == 0 {
		t.Fatal("checked 0 production files")
	}
	if violations == 0 {
		t.Logf("checked %d production Go files across %d packages: 0 unguarded float64 mul+add/sub expressions", checkedFiles, len(pkgDirs))
	}
}
