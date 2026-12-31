// Package must keeps the measuring code readable: a step that fails stops
// the row it belongs to, and Catch turns that stop back into an error.
package must

import (
	"fmt"
	"path/filepath"
	"runtime"
)

// failure is what a failed step panics with. Any other panic is a bug in the
// tool and is left alone.
type failure struct{ err error }

// Do stops the current Catch when err isn't nil.
func Do(err error) {
	if err != nil {
		stop(err)
	}
}

// Get returns v, or stops the current Catch when err isn't nil.
func Get[T any](v T, err error) T {
	if err != nil {
		stop(err)
	}
	return v
}

// True stops the current Catch with the message when ok is false.
func True(ok bool, format string, args ...any) {
	if !ok {
		stop(fmt.Errorf(format, args...))
	}
}

func stop(err error) {
	_, file, line, _ := runtime.Caller(2)
	panic(failure{fmt.Errorf("%s:%d: %w", filepath.Base(file), line, err)})
}

// Catch runs fn and returns the error that stopped it, if any.
func Catch(fn func()) (err error) {
	defer func() {
		switch r := recover().(type) {
		case nil:
		case failure:
			err = r.err
		default:
			panic(r)
		}
	}()
	fn()
	return nil
}
