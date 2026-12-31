package machine

import (
	"os"
	"os/exec"
	"path/filepath"
	"testing"

	"lotaki.dev/bench/fabriq/internal/must"
)

// "A hash of the checkout's changes, new files included".
func TestReview3NewFilesThatGitIsToldNotToShow(t *testing.T) {
	for name, set := range map[string][]string{
		"as git comes":                  nil,
		"status.showUntrackedFiles=no":  {"config", "status.showUntrackedFiles", "no"},
		"a file that isn't to be seen":  {"update-index", "--skip-worktree", "a.go"},
		"a file that .gitignore leaves": {"config", "x.y", "z"},
	} {
		dir := t.TempDir()
		git := func(args ...string) {
			t.Helper()
			if out, err := exec.Command("git", append([]string{"-C", dir, "-c", "user.name=a", "-c", "user.email=a@example.test"}, args...)...).CombinedOutput(); err != nil {
				t.Fatalf("%v: %s", err, out)
			}
		}
		put := func(file, text string) { must.Do(os.WriteFile(filepath.Join(dir, file), []byte(text), 0o600)) }
		git("init", "-q")
		put("a.go", "package a\n")
		put(".gitignore", "local_*.go\n")
		git("add", "-A")
		git("commit", "-qm", "one")
		if set != nil {
			git(set...)
		}
		before := Checkout(dir)
		switch name {
		case "a file that isn't to be seen":
			put("a.go", "package a // slower\n")
		case "a file that .gitignore leaves":
			put("local_x.go", "package a // slower\n")
		default:
			put("b.go", "package a // slower\n")
		}
		if after := Checkout(dir); after.Name() == before.Name() {
			t.Errorf("%s: Go builds something else, and it has the same name %q, clean: %v", name, after.Name(), after.Clean)
		}
	}
}
