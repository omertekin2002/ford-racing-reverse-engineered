/* Runs functions of the original on a snapshot with the processor of this machine: see native.py. 32 bits, no library:
   gcc -m32 -O1 -nostdlib -static -fno-pic -fno-stack-protector -mgeneral-regs-only -Wl,-Ttext=0xe8000000 */
typedef unsigned int u32;
typedef unsigned char u8;

static long sys(long n, long a, long b, long c, long d, long e, long f) {
    long r;
    /* the sixth argument goes into ebp */
    long all[6] = {a, b, c, d, e, f};
    __asm__ volatile("pushl %%ebp; pushl %%ebx; movl 20(%%esi), %%ebp; pushl %%ebp; movl 0(%%esi), %%ebx; movl 4(%%esi), %%ecx; movl 8(%%esi), %%edx;"
                     "movl 16(%%esi), %%edi; movl 12(%%esi), %%esi; popl %%ebp; int $0x80; popl %%ebx; popl %%ebp"
                     : "=a"(r) : "0"(n), "S"(all) : "ecx", "edx", "edi", "memory", "cc");
    return r;
}
static int get(void *p, u32 n) {
    for (u32 k = 0; k < n;) {
        long r = sys(3, 0, (long)p + k, n - k, 0, 0, 0);
        if (r <= 0) sys(252, 0, 0, 0, 0, 0, 0);
        k += r;
    }
    return 0;
}
static void put(const void *p, u32 n) { sys(4, 1, (long)p, n, 0, 0, 0); }

/* what the hooks have seen: kind, eax, edx, ebx, esp + 4 .. + 8, 12 bytes at edx, 12 at ebx */
#define ROOM 65536
struct seen { u32 kind, eax, edx, ebx, arg; u8 at_edx[12], at_ebx[12]; };
struct shared { u32 count; struct seen log[ROOM]; } shared;

static void copy(u8 *to, u32 from) {
    for (int i = 0; i < 12; i++) to[i] = from > 0x10000 ? ((u8 *)from)[i] : 0;
}
/* called by a hook: pushal, pushfl, push kind */
void logger(u32 kind, u32 *s) {
    struct seen *l = &shared.log[shared.count++ % ROOM];
    l->kind = kind & 0xff, l->eax = s[8], l->edx = s[6], l->ebx = s[5], l->arg = s[10];
    if (kind & 0x100) copy(l->at_edx, l->edx), copy(l->at_ebx, l->ebx);
}

struct answer { u32 error, eax, edx, ebx, ecx, eip, address, esp; u8 st0[12]; };
static void fault(int signal, u32 *info, u32 *uc) {
    /* ucontext: flags, link, stack (3), then gs fs es ds edi esi ebp esp ebx edx ecx eax trapno err eip */
    u32 *m = uc + 5;
    struct answer a = {signal, m[11], m[9], m[8], m[10], m[14], signal == 5 ? 0 : info[3], m[7], {0}};
    put(&a, sizeof a);
    sys(37, sys(20, 0, 0, 0, 0, 0, 0), 9, 0, 0, 0, 0);
    /* stays stopped so that the memory can be read */
    for (;;) sys(29, 0, 0, 0, 0, 0, 0);
}

struct order { u32 fn, eax, edx, ebx, ecx, fpcw, esp; } order;
u32 kept;
extern void invoke(struct answer *);
__asm__(".globl invoke\ninvoke:\n pushal\n movl 36(%esp), %edi\n pushl %edi\n movl %esp, kept\n fninit\n fldcw order+20\n cld\n"
        " movl order+4, %eax\n movl order+8, %edx\n movl order+12, %ebx\n movl order+16, %ecx\n movl order+24, %esp\n leal 256(%esp), %ebp\n"
        " call *order\n"
        " movl kept, %esp\n popl %edi\n movl %eax, 4(%edi)\n movl %edx, 8(%edi)\n movl %ebx, 12(%edi)\n movl %ecx, 16(%edi)\n cld\n"
        " fxam\n fnstsw %ax\n andw $0x4500, %ax\n cmpw $0x4100, %ax\n je 1f\n fstpt 32(%edi)\n1: fninit\n popal\n ret\n");
__asm__(".globl _start\n_start: movl %esp, %eax\n andl $-16, %esp\n pushl %eax\n call begin\n");
extern void restorer(void);
__asm__("restorer: movl $173, %eax\n int $0x80\n");

void begin(u32 *stack) {
    static char path[4096];
    u32 head[2], map[2]; /* TEB, number of maps */
    int n = 0;
    for (const char *s = (const char *)stack[2]; *s; s++) path[n++] = *s;
    path[n++] = '/';
    get(head, 8);
    for (u32 i = 0; i < head[1]; i++) {
        get(map, 8);
        for (int k = 0; k < 8; k++) path[n + k] = "0123456789abcdef"[map[0] >> (28 - 4 * k) & 15];
        long f = sys(5, (long)path, 0, 0, 0, 0, 0);
        /* read write execute; private, fixed, no reserve */
        long r = sys(192, map[0], map[1], 7, 0x4012, f, 0);
        sys(6, f, 0, 0, 0, 0, 0);
        if ((u32)r != map[0]) { struct answer a = {99, r, f, map[0], 0, 0, 0, 0, {0}}; put(&a, sizeof a); sys(252, 1, 0, 0, 0, 0, 0); }
    }
    sys(192, 0xe0000000, 0x2000000, 7, 0x4032, -1, 0);
    /* FS is the thread block of the game's main thread */
    u32 segment[4] = {-1, head[0], 0xfffff, 0x51};
    sys(243, (long)segment, 0, 0, 0, 0, 0);
    __asm__ volatile("movw %w0, %%fs" ::"r"(segment[0] * 8 + 3));
    /* the stack of the signals is our own */
    static u8 own[65536];
    u32 alt[3] = {(u32)own, 0, sizeof own};
    sys(186, (long)alt, 0, 0, 0, 0, 0);
    static u32 action[5];
    action[0] = (u32)fault, action[1] = 0x4 | 0x08000000 | 0x04000000, action[2] = (u32)restorer;
    int signals[] = {4, 5, 7, 8, 11};
    for (int i = 0; i < 5; i++) sys(174, signals[i], (long)action, 0, 8, 0, 0);
    u32 hello[2] = {(u32)logger, (u32)&shared};
    put(hello, 8);
    for (;;) {
        static struct answer a;
        get(&order, sizeof order);
        a.error = 0;
        for (int i = 0; i < 12; i++) a.st0[i] = 0;
        invoke(&a);
        put(&a, sizeof a);
    }
}
