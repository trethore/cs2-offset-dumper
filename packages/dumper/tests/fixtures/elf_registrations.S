/* A read-only fixture for the supported x86-64 registration-list prologue. */
.text
.globl CreateInterface
.type CreateInterface,@function
CreateInterface:
#ifdef COMPACT_LIST
 push %r12
 mov %rsi,%r12
 push %rbp
 push %rbx
#else
 push %rbp
 mov %rsp,%rbp
 push %r13
 mov %rsi,%r13
 push %r12
 push %rbx
 sub $8,%rsp
#endif
 mov head(%rip),%rbx
 test %rbx,%rbx
 je .Ldone
.Ldone:
 xor %eax,%eax
#ifdef COMPACT_LIST
 pop %rbx
 pop %rbp
 pop %r12
#else
 add $8,%rsp
 pop %rbx
 pop %r12
 pop %r13
 pop %rbp
#endif
 ret
.size CreateInterface,.-CreateInterface

getter:
 lea instance(%rip),%rax
 ret
.balign 8
other_getter:
#ifdef COMPACT_LIST
 push %rbx
 movzbl guard(%rip),%eax
 test %al,%al
 je .Lcold
 lea instance+7(%rip),%rbx
 and $-8,%rbx
 cmpb $0,ready(%rip)
 jne .Lready
 mov %rbx,%rdi
 movb $1,ready(%rip)
 call .Linit
.Lready:
 mov %rbx,%rax
 pop %rbx
 ret
 .balign 8
.Lcold:
 pop %rbx
.Linit:
 ret
#else
 xor %eax,%eax
 ret
#endif

.section .rodata
first_name: .asciz "Example001"
second_name: .asciz "Other002"
.data
.p2align 3
head: .quad first
first: .quad getter, first_name, second
second: .quad other_getter, second_name
#ifdef CYCLIC_LIST
 .quad first
#else
 .quad 0
#endif
instance: .quad 0
guard: .byte 1
ready: .byte 1
.section .note.GNU-stack,"",@progbits
