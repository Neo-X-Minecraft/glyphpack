#include <stddef.h>
#include <stdint.h>
extern void run_packet(unsigned char codec, unsigned char mask, unsigned char effort, unsigned char pattern, size_t size);
__asm__(".section .gpmarks,\"ax\",@progbits\n.global gp_begin\ngp_begin: nop\nret\n.global gp_end\ngp_end: nop\nret\n.previous\n");
void emit_packet(const uint8_t *data,size_t size) {
    register long call asm("x8") = 64;
    register long fd asm("x0") = 2;
    register const uint8_t *buf asm("x1") = data;
    register size_t count asm("x2") = size;
    asm volatile("svc 0" : "+r"(fd) : "r"(call),"r"(buf),"r"(count) : "memory");
}
int main(int argc, char **argv) {
    if (argc != 6) return 2;
    size_t n = 0;
    for (const char *p = argv[5]; *p; ++p) n = n*10 + *p - '0';
    run_packet(argv[1][0]-'0', argv[2][0]-'0',argv[3][0]-'0',argv[4][0]-'0',n);
    register long status asm("x0") = 0;
    register long exit_group asm("x8") = 94;
    asm volatile("svc 0" : : "r"(status), "r"(exit_group) : "memory");
    __builtin_unreachable();
}
