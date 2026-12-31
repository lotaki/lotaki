// Package must keeps the measuring code readable: a step that fails stops
// the row it belongs to, and Catch turns that stop back into an error.
//
// Every failure has one kind, given where it happens. A wrong answer is the
// only kind that says something about the system for good, so only Right gives
// it, after a comparison. Nothing works a kind out from a text later.
package must

import (
	"cmp"
	"errors"
	"fmt"
	"path/filepath"
	"runtime"
	"slices"
)

// Kind is what sort of failure something was.
type Kind string

// The kinds, the worst last. When a row fails in several ways, the worst one
// counts. Being stopped is worse than breaking down, because it's the reason for
// whatever breaks after it.
const (
	Refused Kind = "refused"      // it was never measured, because of what was asked for
	Slow    Kind = "too slow"     // it took too long, or couldn't keep up
	Lost    Kind = "lost"         // somebody waited for a change, and it never arrived
	Broke   Kind = "broke down"   // something failed, and that says nothing about an answer
	Stopped Kind = "stopped"      // the run was told to end
	Wrong   Kind = "wrong answer" // an answer was compared, and it was wrong
)

var order = []Kind{Refused, Slow, Lost, Broke, Stopped, Wrong}

// Known says whether this is one of the kinds above.
func (k Kind) Known() bool { return slices.Contains(order, k) }

// Worse says whether a kind counts more than another. Any kind is worse than
// none.
func (k Kind) Worse(than Kind) bool { return slices.Index(order, k) > slices.Index(order, than) }

// failure is what a failed step panics with, and what Catch returns. Any other
// panic is a bug in the tool and is left alone.
type failure struct {
	kind Kind
	error
}

func (f failure) Unwrap() error { return f.error }

// Of gives the kind of an error. One that nobody gave a kind is a breakdown,
// several joined errors have the worst kind of them, and no error has none.
func Of(err error) (kind Kind) {
	switch e := err.(type) {
	case nil:
		return ""
	case failure:
		return e.kind
	case interface{ Unwrap() []error }:
		for _, one := range e.Unwrap() {
			if k := Of(one); k.Worse(kind) {
				kind = k
			}
		}
		return kind
	}
	if inner := errors.Unwrap(err); inner != nil {
		return Of(inner)
	}
	return Broke
}

// Has says whether a failure of a kind is anywhere in an error, also below a
// worse one.
func Has(err error, kind Kind) bool {
	switch e := err.(type) {
	case nil:
		return false
	case failure:
		return e.kind == kind || Has(e.error, kind)
	case interface{ Unwrap() []error }:
		return slices.ContainsFunc(e.Unwrap(), func(one error) bool { return Has(one, kind) })
	}
	return Has(errors.Unwrap(err), kind)
}

// Error makes an error of a kind.
func Error(kind Kind, format string, args ...any) error {
	return failure{kind, fmt.Errorf(format, args...)}
}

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

// True stops the current Catch with the message when ok is false. It's for what
// has to be so before anything can be measured or compared. What compares an
// answer is Right.
func True(ok bool, format string, args ...any) {
	if !ok {
		stop(fmt.Errorf(format, args...))
	}
}

// Right stops the current Catch when a comparison shows a wrong answer.
func Right(ok bool, format string, args ...any) {
	if !ok {
		stop(Error(Wrong, format, args...))
	}
}

// Stop stops the current Catch with a failure of a kind.
func Stop(kind Kind, format string, args ...any) { stop(Error(kind, format, args...)) }

func stop(err error) {
	_, file, line, _ := runtime.Caller(2)
	panic(failure{Of(err), fmt.Errorf("%s:%d: %w", filepath.Base(file), line, err)})
}

// All runs every step, also when one before it failed, and stops with all that
// went wrong.
func All(steps ...func()) {
	var errs []error
	for _, step := range steps {
		errs = append(errs, Catch(step))
	}
	if err := errors.Join(errs...); err != nil {
		panic(failure{Of(err), err})
	}
}

// After runs fn at the end of a function. It's for defer, and only for that:
//
//	defer must.After(f.Close)
//
// With a plain defer, a closing that fails takes the place of what failed before
// it, and a wrong answer would be gone. Here the first failure stays, with its
// kind, and what fn says is added to its text.
func After(fn func()) {
	before := recover()
	closing := Catch(fn)
	first, failed := before.(failure)
	switch {
	case before != nil && !failed: // a bug in the tool
		panic(before)
	case failed:
		panic(failure{first.kind, Also(first, closing)})
	case closing != nil:
		panic(closing)
	}
}

// Also adds what went wrong while something was closed to what had failed
// before. Either of them may be nil.
func Also(first, closing error) error {
	if first == nil || closing == nil {
		return cmp.Or(first, closing)
	}
	return failure{Of(first), fmt.Errorf("%w, and closing it failed too: %w", first, closing)}
}

// Catch runs fn and returns the error that stopped it, if any.
func Catch(fn func()) (err error) {
	defer func() {
		switch r := recover().(type) {
		case nil:
		case failure:
			err = r
		default:
			panic(r)
		}
	}()
	fn()
	return nil
}
