// Counts the flush calls a program makes: DYLD_INSERT_LIBRARIES on macOS, LD_PRELOAD on Linux. Each call still goes through.
#define _GNU_SOURCE
#include <stdio.h>
#include <stdarg.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <fcntl.h>
#include <unistd.h>
static atomic_int full, barrier, plain, data;
static void say(void) { fprintf(stderr, "calls while counting: F_FULLFSYNC=%d F_BARRIERFSYNC=%d fsync=%d fdatasync=%d\n", full, barrier, plain, data); }
#ifdef __APPLE__
int fdatasync(int);
static int my_fcntl(int fd, int cmd, ...) { va_list a; va_start(a, cmd); void *p = va_arg(a, void *); va_end(a); if (cmd == F_FULLFSYNC) full++; if (cmd == F_BARRIERFSYNC) barrier++; return fcntl(fd, cmd, p); }
static int my_fsync(int fd) { plain++; return fsync(fd); }
static int my_fdatasync(int fd) { data++; return fdatasync(fd); }
static pid_t my_getppid(void) { full = barrier = plain = data = 0; return getppid(); }
static void my_exit(int c) { say(); _exit(c); }
#define I(n, o) __attribute__((used, section("__DATA,__interpose"))) static struct { const void *a, *b; } i_##o = { (const void *)n, (const void *)o };
I(my_fcntl, fcntl) I(my_fsync, fsync) I(my_fdatasync, fdatasync) I(my_getppid, getppid) I(my_exit, exit)
#else
#include <dlfcn.h>
int fsync(int fd) { static int (*f)(int); if (!f) f = dlsym(RTLD_NEXT, "fsync"); plain++; return f(fd); }
int fdatasync(int fd) { static int (*f)(int); if (!f) f = dlsym(RTLD_NEXT, "fdatasync"); data++; return f(fd); }
pid_t getppid(void) { full = barrier = plain = data = 0; return 1; }
void exit(int c) { say(); _exit(c); }
#endif
