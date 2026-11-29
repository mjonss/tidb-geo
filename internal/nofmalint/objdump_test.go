package nofmalint_test

import (
	"bufio"
	"bytes"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strings"
	"testing"
)

var fusedOpcodeRe = regexp.MustCompile(`\b(FMADD[DS]|FMSUB[DS]|FNMADD[DS]|FNMSUB[DS]|V?FN?M(ADD|SUB)(132|213|231)?(SD|SS|PD|PS))\b`)

// TestCompiledCodeZeroFMAInGeoPackages compiles sphere and ellipsoid with full
// optimizations via `go build -gcflags=-S` for both arm64 and amd64 (GOAMD64=v3)
// and verifies that zero hardware fused multiply-add/sub instructions are
// emitted anywhere in those packages.
func TestCompiledCodeZeroFMAInGeoPackages(t *testing.T) {
	root := filepath.Join("..", "..")
	if _, err := os.Stat(filepath.Join(root, "go.mod")); err != nil {
		t.Fatalf("expected go.mod at %q: %v", root, err)
	}

	targets := []struct {
		name    string
		goarch  string
		goamd64 string
	}{
		{"arm64", "arm64", ""},
		{"amd64-v3", "amd64", "v3"},
	}

	for _, tgt := range targets {
		t.Run(tgt.name, func(t *testing.T) {
			cmd := exec.Command("go", "build", "-gcflags=-S", "./sphere", "./ellipsoid")
			cmd.Dir = root
			cmd.Env = append(os.Environ(),
				"CGO_ENABLED=0",
				"GOARCH="+tgt.goarch,
			)
			if tgt.goamd64 != "" {
				cmd.Env = append(cmd.Env, "GOAMD64="+tgt.goamd64)
			}
			out, err := cmd.CombinedOutput()
			if err != nil {
				t.Fatalf("go build -gcflags=-S (%s): %v\n%s", tgt.name, err, out)
			}

			var curFunc string
			var funcCount, violations int
			sc := bufio.NewScanner(bytes.NewReader(out))
			for sc.Scan() {
				line := sc.Text()
				if strings.Contains(line, " STEXT ") {
					fields := strings.Fields(line)
					if len(fields) >= 1 {
						curFunc = fields[0]
					}
					funcCount++
					continue
				}
				if fusedOpcodeRe.MatchString(line) {
					t.Errorf("%s: unexpected fused instruction in %s: %s", tgt.name, curFunc, strings.TrimSpace(line))
					violations++
				}
			}
			if err := sc.Err(); err != nil {
				t.Fatalf("scan asm: %v", err)
			}
			if funcCount == 0 {
				t.Fatalf("%s: expected compiled functions in sphere/ellipsoid, found 0", tgt.name)
			}
			if violations == 0 {
				t.Logf("%s: verified %d compiled functions in sphere/ellipsoid: 0 fused instructions", tgt.name, funcCount)
			}
		})
	}
}
