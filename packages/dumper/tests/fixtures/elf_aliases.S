.text
.globl CreateInterface
.type CreateInterface,@function
.p2align 4
CreateInterface:
 push %rbp
 mov %rsi,%rbp
 mov %rdi,%rsi
 push %rbx
 mov %rdi,%rbx
 lea first(%rip),%rdi
 sub $8,%rsp
 call strcmp@PLT
 test %eax,%eax
 je .Lsuccess
.macro compare label
 lea \label(%rip),%rdi
 mov %rbx,%rsi
 call strcmp@PLT
 test %eax,%eax
.endm
 compare second
 je .Lsuccess
 compare third
 je .Lsuccess
 compare fourth
 jne .Lfail
 .p2align 4
.Lsuccess:
 test %rbp,%rbp
 je .Lobject
 movl $0,(%rbp)
.Lobject:
 lea instance(%rip),%rax
.Lreturn:
 add $8,%rsp
 pop %rbx
 pop %rbp
 ret
 .p2align 4
.Lfail:
 test %rbp,%rbp
 je .Lnull
 movl $1,(%rbp)
.Lnull:
 xor %eax,%eax
 jmp .Lreturn
.section .rodata
first: .asciz "Alias001"
second: .asciz "Alias002"
third: .asciz "Alias003"
fourth: .asciz "Alias004"
.data
instance: .quad 0
.section .note.GNU-stack,"",@progbits
