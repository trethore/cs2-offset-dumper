/* A read-only fixture for the supported x86-64 registration-list prologue. */
.text
.globl CreateInterface
.type CreateInterface,@function
CreateInterface:
 push %rbp
 mov %rsp,%rbp
 push %r13
 mov %rsi,%r13
 push %r12
 push %rbx
 sub $8,%rsp
 mov head(%rip),%rbx
 test %rbx,%rbx
 je .Ldone
.Ldone:
 xor %eax,%eax
 add $8,%rsp
 pop %rbx
 pop %r12
 pop %r13
 pop %rbp
 ret
.size CreateInterface,.-CreateInterface

getter:
 lea instance(%rip),%rax
 ret
other_getter:
 xor %eax,%eax
 ret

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
.section .note.GNU-stack,"",@progbits
