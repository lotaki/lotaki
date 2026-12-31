// Records every file change under $REC_DIR, in order, into $REC_LOG. Can also fail a chosen flush.
// Linux: LD_PRELOAD. macOS: DYLD_INSERT_LIBRARIES with __interpose.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/uio.h>
#include <unistd.h>
#include <limits.h>
#ifdef __linux__
#include <sys/syscall.h>
#endif
// ops
enum { WRITE=1, TRUNC=2, SYNC=3, CREATE=4, MKDIR=5, RENAME=6, UNLINK=7, RMDIR=8, MARK=9, ALARM=10, FAILSYNC=11, LINK=12 };
static pthread_mutex_t mu; static pthread_once_t once=PTHREAD_ONCE_INIT;
static char dir[PATH_MAX]; static size_t dirlen; static int logfd=-1; static long nsync_=0, fail_at=0; static int fail_drop=0, nosync=0;
// a disk that's full or fails, set by the program itself: kind 1 one flush fails with EIO; from the n-th call on, until it's taken back: 2 nothing new fits (writes and new files), 3 only writes fail, 4 only flushes notice it, 5 every flush fails with EIO.
// Only under `only`, if that isn't empty. The write that meets the full disk still gets half of its bytes in.
static int fkind=0; static long fat=0, fcount=0, fhits=0; static char only[256];
typedef struct { uint64_t ino; int is_dir; char path[1024]; } Fd;
static Fd fds[4096];
typedef struct Undo { uint64_t ino; off_t off; size_t len, had; off_t size; char*old; struct Undo*next; } Undo; static Undo*undo;
#ifdef __APPLE__
#define REAL(name) name
#define WRAP(name) my_##name
#else
#define REAL(name) real_##name
#define WRAP(name) name
#define DECL(ret,name,...) static ret (*real_##name)(__VA_ARGS__);
DECL(int,open,const char*,int,...) DECL(int,open64,const char*,int,...) DECL(int,openat,int,const char*,int,...) DECL(int,openat64,int,const char*,int,...)
DECL(ssize_t,write,int,const void*,size_t) DECL(ssize_t,pwrite,int,const void*,size_t,off_t) DECL(ssize_t,pwrite64,int,const void*,size_t,off_t)
DECL(ssize_t,writev,int,const struct iovec*,int) DECL(ssize_t,pwritev,int,const struct iovec*,int,off_t) DECL(ssize_t,pwritev64,int,const struct iovec*,int,off_t)
DECL(int,ftruncate,int,off_t) DECL(int,ftruncate64,int,off_t) DECL(int,fsync,int) DECL(int,fdatasync,int)
DECL(int,rename,const char*,const char*) DECL(int,renameat,int,const char*,int,const char*) DECL(int,unlink,const char*) DECL(int,unlinkat,int,const char*,int) DECL(int,rmdir,const char*) DECL(int,mkdir,const char*,mode_t)
DECL(void*,mmap,void*,size_t,int,int,int,off_t) DECL(void*,mmap64,void*,size_t,int,int,int,off_t)
DECL(int,fallocate64,int,int,off_t,off_t) DECL(ssize_t,copy_file_range,int,off_t*,int,off_t*,size_t,unsigned) DECL(int,link,const char*,const char*) DECL(int,sync_file_range,int,off_t,off_t,unsigned)
#endif
static void init(void){
  pthread_mutexattr_t a; pthread_mutexattr_init(&a); pthread_mutexattr_settype(&a,PTHREAD_MUTEX_RECURSIVE); pthread_mutex_init(&mu,&a);
#ifndef __APPLE__
#define L(n) real_##n=dlsym(RTLD_NEXT,#n);
  L(open)L(open64)L(openat)L(openat64)L(write)L(pwrite)L(pwrite64)L(writev)L(pwritev)L(pwritev64)L(ftruncate)L(ftruncate64)L(fsync)L(fdatasync)L(rename)L(renameat)L(unlink)L(unlinkat)L(rmdir)L(mkdir)L(mmap)L(mmap64)L(fallocate64)L(copy_file_range)L(link)L(sync_file_range)
#endif
  const char*d=getenv("REC_DIR"); const char*l=getenv("REC_LOG");
  if(getenv("REC_NOSYNC"))nosync=1; if(getenv("REC_FAIL_SYNC"))fail_at=atol(getenv("REC_FAIL_SYNC")); if(getenv("REC_FAIL_DROP"))fail_drop=atoi(getenv("REC_FAIL_DROP"));
  if(d&&l){ if(!realpath(d,dir)){dir[0]=0;} dirlen=strlen(dir); logfd=REAL(open)(l,O_WRONLY|O_CREAT|O_APPEND,0644); }
}
#define INIT pthread_once(&once,init)
#define LOCK INIT; pthread_mutex_lock(&mu)
#define UNLOCK do{int e_=errno; pthread_mutex_unlock(&mu); errno=e_;}while(0)
static int absp(int at,const char*p,char*out){ // resolves the parent, keeps the last component
  char t[PATH_MAX];
  if(p[0]=='/')snprintf(t,sizeof t,"%s",p); else { char c[PATH_MAX]; if(at==AT_FDCWD){if(!getcwd(c,sizeof c))return 0;} else if(at>=0&&at<4096&&fds[at].ino){snprintf(c,sizeof c,"%s%s%s",dir,fds[at].path[0]?"/":"",fds[at].path);} else return 0; snprintf(t,sizeof t,"%s/%s",c,p); }
  size_t n=strlen(t); while(n>1&&t[n-1]=='/')t[--n]=0;
  char*s=strrchr(t,'/'); if(!s)return 0; char base[NAME_MAX+1]; snprintf(base,sizeof base,"%s",s+1); if(s==t)s[1]=0; else *s=0;
  char r[PATH_MAX]; if(!realpath(t,r))return 0; if(!strcmp(base,"."))snprintf(out,PATH_MAX,"%s",r); else snprintf(out,PATH_MAX,"%s/%s",r,base); return 1; }
static const char* rel(int at,const char*p,char*buf){ if(!dirlen||logfd<0)return 0; int e=errno; int ok=absp(at,p,buf); errno=e; if(!ok)return 0; if(strncmp(buf,dir,dirlen)||(buf[dirlen]!='/'&&buf[dirlen]))return 0; return buf[dirlen]?buf+dirlen+1:buf+dirlen; }
static void put(int op,uint64_t ino,uint64_t off,uint64_t aux,const char*p1,const char*p2,const void*data,uint64_t len){
  if(logfd<0)return; int e=errno; uint32_t l1=p1?strlen(p1):0,l2=p2?strlen(p2):0; size_t tot=1+8*3+4+4+8+l1+l2+len; char*b=malloc(tot),*q=b;
  *q++=op; memcpy(q,&ino,8);q+=8; memcpy(q,&off,8);q+=8; memcpy(q,&aux,8);q+=8; memcpy(q,&l1,4);q+=4; memcpy(q,&l2,4);q+=4; memcpy(q,&len,8);q+=8; if(l1)memcpy(q,p1,l1);q+=l1; if(l2)memcpy(q,p2,l2);q+=l2; if(len)memcpy(q,data,len);
  size_t w=0; while(w<tot){ssize_t r=REAL(write)(logfd,b+w,tot-w); if(r<0){if(errno==EINTR)continue; abort();} w+=r;} free(b); errno=e; }
static int hit(const char*r){ if(!fkind||!r||strncmp(r,only,strlen(only)))return 0; fcount++; if(fkind==1?fcount==fat:fcount>=fat){fhits++;return 1;} return 0; }
static Fd* tr(int fd){ return (fd>=0&&fd<4096&&fds[fd].ino)?&fds[fd]:0; }
static void opened(int fd,const char*r,int existed,int flags){ if(fd<0||fd>=4096)return; int e=errno; if(!r){fds[fd].ino=0;errno=e;return;} struct stat st; fstat(fd,&st);
  fds[fd].ino=st.st_ino; fds[fd].is_dir=S_ISDIR(st.st_mode); snprintf(fds[fd].path,sizeof fds[fd].path,"%s",r);
  if((flags&O_CREAT)&&!existed)put(CREATE,st.st_ino,0,0,r,0,0,0); else if((flags&O_TRUNC)&&(flags&O_ACCMODE)!=O_RDONLY&&!fds[fd].is_dir)put(TRUNC,st.st_ino,0,0,r,0,0,0); errno=e; }
static int openers(int at,const char*p,int f,mode_t m,int (*go)(int,const char*,int,mode_t)){ LOCK; char b[PATH_MAX]; const char*r=rel(at,p,b); struct stat st; int ex=r?lstat(b,&st)==0:1; if(!ex&&(f&O_CREAT)&&fkind==2&&hit(r)){errno=ENOSPC; UNLOCK; return -1;} int fd=go(at,p,f,m); if(fd>=0)opened(fd,r,ex,f); UNLOCK; return fd; }
static void remember(Fd*f,int fd,off_t off,size_t len){ if(!fail_drop||!fail_at)return; char p[PATH_MAX]; snprintf(p,sizeof p,"%s/%s",dir,f->path); struct stat st; fstat(fd,&st); Undo*u=calloc(1,sizeof*u); u->ino=f->ino;u->off=off;u->len=len;u->size=st.st_size; u->old=calloc(1,len?len:1); int r=REAL(open)(p,O_RDONLY); if(r>=0){ssize_t g=pread(r,u->old,len,off);u->had=g>0?g:0;close(r);} u->next=undo;undo=u; }
static void forget(uint64_t ino){ Undo**p=&undo; while(*p){ if((*p)->ino==ino){Undo*u=*p;*p=u->next;free(u->old);free(u);} else p=&(*p)->next; } }
static void revert(Fd*f,uint64_t ino){ char p[PATH_MAX]; snprintf(p,sizeof p,"%s/%s",dir,f->path); int w=REAL(open)(p,O_WRONLY); for(Undo*u=undo;u;u=u->next)if(u->ino==ino&&w>=0){ (void)!REAL(pwrite)(w,u->old,u->len,u->off); } if(w>=0)close(w); forget(ino); }
// aux: 1 fsync, 2 fdatasync, 3 F_FULLFSYNC, 4 F_BARRIERFSYNC
static int syncer(int fd,int kind,int (*go)(int)){ LOCK; Fd*f=tr(fd); int r; if(!f){r=go(fd);UNLOCK;return r;} nsync_++;
  if((fkind==1||fkind>=4)&&hit(f->path)){ put(FAILSYNC,f->ino,0,kind,f->path,0,0,0); errno=fkind==4?ENOSPC:EIO; r=-1; UNLOCK; return r; }
  if(fail_at&&nsync_==fail_at){ put(FAILSYNC,f->ino,fail_drop,kind,f->path,0,0,0); if(fail_drop&&!f->is_dir)revert(f,f->ino); errno=EIO; r=-1; UNLOCK; return r; }
  r=nosync?0:go(fd); if(r==0){put(SYNC,f->ino,f->is_dir,kind,f->path,0,0,0); forget(f->ino);} UNLOCK; return r; }
static off_t wpos(int fd,ssize_t n){ int fl=fcntl(fd,F_GETFL); off_t p=lseek(fd,0,SEEK_CUR); (void)fl; return p-n; }
static ssize_t gow(int fd,const struct iovec*v,int c,off_t off,int pos){ // one code path for all writes
  Fd*f=tr(fd); size_t tot=0; for(int i=0;i<c;i++)tot+=v[i].iov_len; off_t at=off;
  if(f&&!pos){ int fl=fcntl(fd,F_GETFL); struct stat st; fstat(fd,&st); at=(fl&O_APPEND)?st.st_size:lseek(fd,0,SEEK_CUR); }
  struct iovec half; if(f&&(fkind==2||fkind==3)&&tot&&hit(f->path)){ if(fhits>1||v[0].iov_len<2){errno=ENOSPC;return -1;} half.iov_base=v[0].iov_base; half.iov_len=v[0].iov_len/2; v=&half; c=1; tot=half.iov_len; }
  if(f)remember(f,fd,at,tot);
  ssize_t n = pos ? (c==1?REAL(pwrite)(fd,v[0].iov_base,v[0].iov_len,off):
#ifdef __APPLE__
   pwritev(fd,v,c,off)
#else
   real_pwritev(fd,v,c,off)
#endif
   ) : (c==1?REAL(write)(fd,v[0].iov_base,v[0].iov_len):REAL(writev)(fd,v,c));
  if(f&&n>0){ if(!pos)at=wpos(fd,n); char*b=malloc(n); size_t k=0; for(int i=0;i<c&&k<(size_t)n;i++){size_t m=v[i].iov_len; if(m>(size_t)n-k)m=n-k; memcpy(b+k,v[i].iov_base,m); k+=m;} put(WRITE,f->ino,at,0,f->path,0,b,n); free(b); } return n; }
#define TRACKED(fd) (logfd>=0&&(fd)!=logfd&&tr(fd))
static int trunc_(int fd,off_t len,int(*go)(int,off_t)){ LOCK; Fd*f=tr(fd); if(f){struct stat st;fstat(fd,&st); if(len<st.st_size&&st.st_size-len<(1<<26))remember(f,fd,len,st.st_size-len);} int r=go(fd,len); if(f&&r==0)put(TRUNC,f->ino,len,0,f->path,0,0,0); UNLOCK; return r; }
static int ren(int a,const char*o,int b,const char*n){ LOCK; char x[PATH_MAX],y[PATH_MAX]; const char*r1=rel(a,o,x),*r2=rel(b,n,y); struct stat st; if(r1)lstat(x,&st);
#ifdef __APPLE__
  int r=renameat(a,o,b,n);
#else
  int r=real_renameat(a,o,b,n);
#endif
  if(r==0&&(r1||r2)){ put(RENAME,r1?st.st_ino:0,0,0,r1?r1:"",r2?r2:"",0,0); if(r1&&r2){size_t l=strlen(r1); for(int i=0;i<4096;i++)if(fds[i].ino&&!strncmp(fds[i].path,r1,l)&&(!fds[i].path[l]||fds[i].path[l]=='/')){char t[1024];snprintf(t,sizeof t,"%s%s",r2,fds[i].path+l);strcpy(fds[i].path,t);}} } UNLOCK; return r; }
static int rm_(int at,const char*p,int fl){ LOCK; char b[PATH_MAX]; const char*r1=rel(at,p,b); struct stat st; if(r1)lstat(b,&st);
#ifdef __APPLE__
  int r=unlinkat(at,p,fl);
#else
  int r=real_unlinkat(at,p,fl);
#endif
  if(r==0&&r1)put(fl&AT_REMOVEDIR?RMDIR:UNLINK,st.st_ino,0,0,r1,0,0,0); UNLOCK; return r; }
static int mk_(const char*p,mode_t m){ LOCK; char b[PATH_MAX]; const char*r1=rel(AT_FDCWD,p,b);
  if(r1&&fkind==2&&hit(r1)){errno=ENOSPC; UNLOCK; return -1;}
#ifdef __APPLE__
  int r=mkdir(p,m);
#else
  int r=real_mkdir(p,m);
#endif
  if(r==0&&r1){struct stat st;lstat(b,&st);put(MKDIR,st.st_ino,0,0,r1,0,0,0);} UNLOCK; return r; }
// called by the harness
__attribute__((visibility("default"))) void rec_mark(uint64_t kind,uint64_t lsn){ LOCK; put(MARK,kind,lsn,0,0,0,0,0); UNLOCK; }
__attribute__((visibility("default"))) long rec_syncs(void){ return nsync_; }
// see fkind. Returns how many calls it has failed since the last time.
__attribute__((visibility("default"))) long rec_fault(int kind,long n,const char*under){ LOCK; long h=fhits; fkind=kind; fat=n; fcount=fhits=0; snprintf(only,sizeof only,"%s",under?under:""); UNLOCK; return h; }
#ifdef __APPLE__
static int g_open(int at,const char*p,int f,mode_t m){return openat(at,p,f,m);}
static int my_open(const char*p,int f,...){ mode_t m=0; if(f&O_CREAT){va_list a;va_start(a,f);m=va_arg(a,int);va_end(a);} return openers(AT_FDCWD,p,f,m,g_open);}
static int my_openat(int d,const char*p,int f,...){ mode_t m=0; if(f&O_CREAT){va_list a;va_start(a,f);m=va_arg(a,int);va_end(a);} return openers(d,p,f,m,g_open);}
static ssize_t my_write(int fd,const void*b,size_t n){ INIT; if(!TRACKED(fd))return write(fd,b,n); LOCK; struct iovec v={(void*)b,n}; ssize_t r=gow(fd,&v,1,0,0); UNLOCK; return r;}
static ssize_t my_pwrite(int fd,const void*b,size_t n,off_t o){ INIT; if(!TRACKED(fd))return pwrite(fd,b,n,o); LOCK; struct iovec v={(void*)b,n}; ssize_t r=gow(fd,&v,1,o,1); UNLOCK; return r;}
static ssize_t my_writev(int fd,const struct iovec*v,int c){ INIT; if(!TRACKED(fd))return writev(fd,v,c); LOCK; ssize_t r=gow(fd,v,c,0,0); UNLOCK; return r;}
static ssize_t my_pwritev(int fd,const struct iovec*v,int c,off_t o){ INIT; if(!TRACKED(fd))return pwritev(fd,v,c,o); LOCK; ssize_t r=gow(fd,v,c,o,1); UNLOCK; return r;}
static int my_ftruncate(int fd,off_t l){return trunc_(fd,l,ftruncate);}
static int g_fsync(int fd){return fsync(fd);} static int g_full(int fd){return fcntl(fd,F_FULLFSYNC);} static int g_barrier(int fd){return fcntl(fd,85);}
static int my_fsync(int fd){return syncer(fd,1,g_fsync);}
static int my_fcntl(int fd,int cmd,...){ va_list a;va_start(a,cmd);long x=va_arg(a,long);va_end(a); if(cmd==F_FULLFSYNC)return syncer(fd,3,g_full); if(cmd==85)return syncer(fd,4,g_barrier); int r=fcntl(fd,cmd,x); if((cmd==F_DUPFD||cmd==F_DUPFD_CLOEXEC)&&r>=0&&r<4096){LOCK; if(tr(fd))fds[r]=fds[fd]; UNLOCK;} 
 if(cmd==F_PREALLOCATE||cmd==F_PUNCHHOLE){LOCK; if(tr(fd))put(ALARM,cmd,0,0,"fcntl",0,0,0); UNLOCK;} return r;}
static int my_rename(const char*o,const char*n){return ren(AT_FDCWD,o,AT_FDCWD,n);} static int my_renameat(int a,const char*o,int b,const char*n){return ren(a,o,b,n);}
static int my_unlink(const char*p){return rm_(AT_FDCWD,p,0);} static int my_unlinkat(int d,const char*p,int f){return rm_(d,p,f);} static int my_rmdir(const char*p){return rm_(AT_FDCWD,p,AT_REMOVEDIR);} static int my_mkdir(const char*p,mode_t m){return mk_(p,m);}
static int my_close(int fd){ LOCK; if(fd>=0&&fd<4096)fds[fd].ino=0; UNLOCK; return close(fd);}
static void* my_mmap(void*a,size_t l,int p,int fl,int fd,off_t o){ if((fl&MAP_SHARED)&&(p&PROT_WRITE)&&tr(fd))put(ALARM,1,0,0,"mmap",0,0,0); return mmap(a,l,p,fl,fd,o);}
#define IP(n) __attribute__((used)) static struct{const void*r;const void*o;} ip_##n __attribute__((section("__DATA,__interpose")))={(const void*)(uintptr_t)&my_##n,(const void*)(uintptr_t)&n};
IP(open)IP(openat)IP(write)IP(pwrite)IP(writev)IP(pwritev)IP(ftruncate)IP(fsync)IP(fcntl)IP(rename)IP(renameat)IP(unlink)IP(unlinkat)IP(rmdir)IP(mkdir)IP(close)IP(mmap)
#else
#define MODE mode_t m=0; if((f&O_CREAT)||(f&O_TMPFILE)==O_TMPFILE){va_list a;va_start(a,f);m=va_arg(a,int);va_end(a);}
static int g_open(int at,const char*p,int f,mode_t m){return real_openat64(at,p,f,m);}
int open(const char*p,int f,...){MODE return openers(AT_FDCWD,p,f,m,g_open);} int open64(const char*p,int f,...){MODE return openers(AT_FDCWD,p,f|O_LARGEFILE,m,g_open);}
int openat(int d,const char*p,int f,...){MODE return openers(d,p,f,m,g_open);} int openat64(int d,const char*p,int f,...){MODE return openers(d,p,f|O_LARGEFILE,m,g_open);}
#define W(body_plain,vec,cnt,o,pos) INIT; if(!TRACKED(fd))return body_plain; LOCK; ssize_t r=gow(fd,vec,cnt,o,pos); UNLOCK; return r;
ssize_t write(int fd,const void*b,size_t n){struct iovec v={(void*)b,n}; W(real_write(fd,b,n),&v,1,0,0)}
ssize_t pwrite(int fd,const void*b,size_t n,off_t o){struct iovec v={(void*)b,n}; W(real_pwrite(fd,b,n,o),&v,1,o,1)}
ssize_t pwrite64(int fd,const void*b,size_t n,off_t o){struct iovec v={(void*)b,n}; W(real_pwrite64(fd,b,n,o),&v,1,o,1)}
ssize_t writev(int fd,const struct iovec*v,int c){W(real_writev(fd,v,c),v,c,0,0)}
ssize_t pwritev(int fd,const struct iovec*v,int c,off_t o){W(real_pwritev(fd,v,c,o),v,c,o,1)} ssize_t pwritev64(int fd,const struct iovec*v,int c,off_t o){W(real_pwritev(fd,v,c,o),v,c,o,1)}
int ftruncate(int fd,off_t l){INIT;return trunc_(fd,l,real_ftruncate);} int ftruncate64(int fd,off_t l){INIT;return trunc_(fd,l,real_ftruncate);}
int fsync(int fd){INIT;return syncer(fd,1,real_fsync);} int fdatasync(int fd){INIT;return syncer(fd,2,real_fdatasync);}
int rename(const char*o,const char*n){return ren(AT_FDCWD,o,AT_FDCWD,n);} int renameat(int a,const char*o,int b,const char*n){return ren(a,o,b,n);}
int unlink(const char*p){return rm_(AT_FDCWD,p,0);} int unlinkat(int d,const char*p,int f){return rm_(d,p,f);} int rmdir(const char*p){return rm_(AT_FDCWD,p,AT_REMOVEDIR);} int mkdir(const char*p,mode_t m){return mk_(p,m);}
int close(int fd){ LOCK; if(fd>=0&&fd<4096&&fd!=logfd)fds[fd].ino=0; UNLOCK; return syscall(SYS_close,fd);}
static void alarm_(int fd,const char*w){LOCK; if(tr(fd))put(ALARM,0,0,0,w,0,0,0); UNLOCK;}
void* mmap(void*a,size_t l,int p,int fl,int fd,off_t o){INIT; if((fl&MAP_SHARED)&&(p&PROT_WRITE))alarm_(fd,"mmap"); return real_mmap(a,l,p,fl,fd,o);} void* mmap64(void*a,size_t l,int p,int fl,int fd,off_t o){INIT; if((fl&MAP_SHARED)&&(p&PROT_WRITE))alarm_(fd,"mmap"); return real_mmap(a,l,p,fl,fd,o);}
int fallocate64(int fd,int m,off_t o,off_t l){INIT; alarm_(fd,"fallocate"); return real_fallocate64(fd,m,o,l);}
ssize_t copy_file_range(int a,off_t*b,int c,off_t*d,size_t l,unsigned f){INIT; alarm_(c,"copy_file_range"); return real_copy_file_range(a,b,c,d,l,f);}
int link(const char*o,const char*n){INIT; char b[PATH_MAX]; if(rel(AT_FDCWD,n,b)){LOCK;put(ALARM,0,0,0,"link",0,0,0);UNLOCK;} return real_link(o,n);}
int sync_file_range(int fd,off_t o,off_t l,unsigned f){INIT; alarm_(fd,"sync_file_range"); return real_sync_file_range(fd,o,l,f);}
#endif
