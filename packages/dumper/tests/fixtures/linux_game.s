# Linked at zero and read through an in-memory MemoryView; never executed.
.text
.globl _start
_start:
.org 0x1000
client:
 mov buttons(%rip), %rax
 ret
 .fill 8,1,0xcc
 mov 0x88(%rdi),%rax
 ret
lookup:
 mov entities(%rip),%rax
 sar $9,%r15d
 movslq %r15d,%r15
 mov 0x10(%rax,%r15,8),%rax

 lea input_object(%rip),%rax
 ret
.org client+0x60
 movzbl %r8b,%r8d
 mov %rdi,entity_list(%rip)
 .byte 0xe9
 .long lookup - . - 4
.org client+0x80
 lea clock_warning(%rip),%rdx
 mov %rsi,global_slot(%rip)
 mov %rdx,0x28(%rsi)
 ret
clock_warning: ret
.org client+0xa0
 lea rules_slot(%rip),%rax
 mov 0x4c(%rbx),%esi
 mov (%rax),%rdi
 mov (%rdi),%rax
 call *0xf8(%rax)
.org client+0xd0
 lea sensitivity_handle(%rip),%rax
 movss %xmm0,0x124(%r12)
 mov 0x10(%rax),%rax
 mulss 0x38(%rax),%xmm0
.org client+0x200
input_object: .quad input_vtable
 .quad 0,type_info
input_vtable: .quad lookup
type_info: .quad 0,type_name_input
type_name_input: .asciz "10CCSGOInput"
.org client+0x400
buttons: .quad button
entities: .quad entity_system
entity_list: .quad entity_system
global_slot: .quad global_vars
.org client+0x430
global_vars:
.org global_vars+0x28
 .quad clock_warning
.org client+0x480
button: .quad 2, jump
 .org button+0x30
 .long 0
 .org button+0x88
 .quad 0
jump: .asciz "jump"

.org client+0x600
rules_slot: .quad rules
rules: .quad rules_vtable
 .quad 0,rules_info
rules_vtable: .quad lookup
rules_info: .quad 0,rules_name
rules_name: .asciz "13C_CSGameRules"
.org client+0x680
sensitivity_handle: .quad 0,0,sensitivity
sensitivity: .quad sensitivity_name
 .org sensitivity+0x38
 .float 1.5
sensitivity_name: .asciz "sensitivity"

.org client+0x800
.macro controller_getter slot
 call *0x310(%rax)
 mov \slot(%rip),%rax
 pop %rbp
 ret
 nopl (%rax)
 mov \slot(%rip),%rax
 ret
.endm
 controller_getter controller_slot
 controller_getter decoy_slot
 lea renderer_slot(%rip),%rax
 mov $-1,%esi
 mov (%rax),%rdi
 mov (%rdi),%rax
 call *0x40(%rax)

.org client+0x900
controller_slot: .quad controller
renderer_slot: .quad renderer
decoy_slot: .quad renderer
.macro typed_object obj, type
\obj: .quad 1f
 .quad 0,2f
1: .quad lookup
2: .quad 0,3f
3: .asciz "\type"
 .balign 8
.endm
 typed_object controller,19CCSPlayerController
 typed_object renderer,11CViewRender

.org client+0xa00
glow_slot: .quad glow
planted_head: .quad 0
weapon_storage: .quad 0
reservation_slot: .quad 0
 typed_object glow,12CGlowManager
.org client+0xa80
 typed_object prediction,11CPrediction
.org prediction+0x58
prediction_pawn: .quad 0,0

.org client+0xb00
 mov glow_slot(%rip),%r8
 mov 0x18(%r8),%esi
 test %esi,%esi
.org client+0xb20
 mov weapon_storage(%rip),%rax
 mov %rbx,(%rax,%r12,8)
 cmpb $0,0x270(%rbx)
 mov weapon_storage(%rip),%rdx
 movslq %esi,%rcx
 xor %eax,%eax
 .byte 0xeb,9
.org client+0xb60
 pxor %xmm2,%xmm2
 mov %rbx,planted_head(%rip)
 movups %xmm2,0x148(%rbx)
 mov planted_head(%rip),%r14
 test %r14,%r14
 .byte 0x0f,0x84
 .long 12
 cmpb $0,0x160(%r14)
.org client+0xba0
 mov -0x34(%rbp),%eax
 .byte 0x4d,0x89,0xac,0x24
 .long prediction_pawn-prediction
 .byte 0x41,0x89,0x84,0x24
 .long 0x68
 .byte 0x4d,0x39,0xac,0x24
 .long prediction_pawn-prediction
 .byte 0x0f,0x84
 .long 24
 .byte 0x49,0xc7,0x84,0x24
 .long prediction_pawn-prediction+8,0
 .byte 0x49,0xc7,0x84,0x24
 .long prediction_pawn-prediction,0
.org client+0xc00
 mov %rax,%rdi
 mov %rax,%rbx
 call reservation_ctor
 mov -0x100(%rbp),%rax
 mov %rbx,reservation_slot(%rip)
 lea -0x18(%rax),%rdi
.org client+0xc30
 lea 0x148(%rdi),%rdx
 test %eax,%eax
 je .+0x1c
 sub $1,%eax
 cltq
 imul $0x440,%rax,%rax
 cmp $0x3fff,%dx
 ja .+0x58
 addl $1,0x128(%rdi)
 test %rsi,%rsi
 lea client+0xe00(%rip),%r8
 mov %r13,%rsi
 lea client+0xe40(%rip),%rcx
 movss client+0xe00(%rip),%xmm0
 mulss 4(%rbx),%xmm1
 mulss (%rbx),%xmm0
.org client+0xcc0
reservation_ctor:
 push %rbp
 lea reservation_vtable(%rip),%rax
 mov %rax,(%rdi)
 pop %rbp
 ret
.org client+0xd00
 .quad 0,reservation_info
reservation_vtable: .quad lookup
reservation_info: .quad 0,reservation_type
reservation_type: .asciz "40CServerConfirmedReservationCheckCallback"

.org 0x2000
engine:
 mov %eax,%edx
 mov %r14,%rsi
 add $8,%r12
 mov %edx,build_number(%rip)
 lea patch_string(%rip),%rdi
.org engine+0x24
 mov window_width(%rip),%eax
 mov %eax,(%r12)
 mov window_height(%rip),%eax
 mov %eax,(%rbx)
 pop %rbx
 pop %r12
 pop %rbp
 ret
.org engine+0x40
network_client_getter:
 mov 0x128(%rdi),%rax
 ret
 mov 0x110(%rdi),%edx
 lea signon_format(%rip),%rdi
 mov 0x114(%rbx),%ecx
 lea maxclients_format(%rip),%rdx

.org engine+0x70
 # Decoy with the same diagnostic but no field load unless a test enables it.
 .byte 0x90,0x97
 .long 0x124
 lea signon_format(%rip),%rdi
.org engine+0x90
tick_trace:
 mov 0x130(%rbx),%r8d
 .org tick_trace+48,0x90
 mov 0x148(%rbx),%ecx
 .org tick_trace+77,0x90
 push %r12
 cvtss2sd %xmm0,%xmm0
 lea tick_format(%rip),%rdx

.org engine+0x100
build_number: .long 12345
patch_string: .asciz "1.23.4.5"
.org engine+0x140
window_height: .long 720
.org engine+0x158
window_width: .long 1280
.org engine+0x200
service:
.org service+0x50
 .quad entity_system
entity_system: .quad 0

.org engine+0x300
network_service: .quad service_vtable
.org network_service+0x128
 .quad network_client
service_vtable:
 .zero 24*8
 .quad network_client_getter
network_client: .quad net_vtable
 .quad 0,net_typeinfo
net_vtable: .quad network_client_getter
net_typeinfo: .quad 0,net_type_name
net_type_name: .asciz "18CNetworkGameClient"
signon_format: .asciz "Received signon %i when at %i\n"
maxclients_format: .asciz "Bad maxclients (%u) from server.\n"
tick_format: .asciz "[s%5d c%5d t%6.3f] ClientPollNetworking client tick += %d -> %d\n"

.org engine+0x800
 call *0x60(%rax)
 test %al,%al
 jz 1f
 movl $-1,0x160(%rbx)
1: pop %rbx
 pop %r12
 pop %rbp
 ret
.org engine+0x830
 movzbl 0x72(%r13),%eax
 mov %al,0x164(%rbx)
 call network_client_getter
.org engine+0x850
 movslq %esi,%rdx
 lea (%rdx,%rdx,2),%rdx
 mov 0x170(%rdi,%rdx,8),%edi
 mov (%rax),%rdx
 mov 0x270(%rdx),%r8

.org 0x3000
schema:
.org schema+0x200
system:
.org system+0x1f0
 .long 1,0
 .quad scopes
scopes: .quad scope

.org 0x4000
scope:
 .quad 0
 .asciz "libfixture.so"
 .org scope+0x108
 .quad global
 .org scope+0x560
class_hash:
 .long 32,256,3,3
 .org class_hash+0xa0
 .quad class_node
 .org scope+0x4dd0
enum_hash:
 .long 32,256,2,1
 .org enum_hash+0xa0
 .quad enum_node
 .org scope+0x9700
class_node: .quad 0,parent_node,class_info
parent_node: .quad 0,root_node,parent_info
root_node: .quad 0,0,root_info
enum_node: .quad 0,0,enum_info
class_info:
 .quad class_info,class_name,module_name,0
 .long 64
 .short 1,3
 .org class_info+0x30
 .quad field,parent_link,0,metadata
field: .quad field_name,field_type
 .long 24,0
 .quad 0
parent_link: .quad 0,parent_info
parent_info: .quad parent_info,parent_name,module_name,0
 .org parent_info+0x38
 .quad root_link
 .org parent_info+0x50
root_link: .quad 0,root_info
root_info: .quad root_info,root_name,module_name,0
 .org root_info+0x50
root_name: .asciz "Root"
field_type: .quad 0,type_name
metadata: .quad metadata_name,0,callback_tag,callback_value,var_tag,var_value
callback_value: .quad callback_name
var_value: .quad field_name,var_type
callback_name: .asciz "OnScoreChanged"
callback_tag: .asciz "MNetworkChangeCallback"
var_tag: .asciz "MNetworkVarNames"
var_type: .asciz "unsigned int"
enum_info:
 .quad enum_info,enum_name,module_name
 .byte 4,4,0,0
 .short 1,0
 .quad enum_members
enum_members: .quad member_name,-1,0,0
class_name: .asciz "FixturePlayer"
module_name: .asciz "fixture"
parent_name: .asciz "Entity"
field_name: .asciz "score"
type_name: .asciz "int32"
metadata_name: .asciz "MNotSaved"
enum_name: .asciz "State"
member_name: .asciz "Invalid"

.org 0xe000
global:
 .quad 0
 .asciz "!GlobalTypes"
 .org global+0x560
 .long 32
 .org global+0x4dd0
 .long 32
 .org global+0x9700
 .byte 0

.org 0x18000
input_system:
 lea dispatch_slot(%rip),%rax
 mov %edx,%esi
 mov (%rax),%rdi
 mov (%rdi),%rax
 ret
.org input_system+0x400
dispatch_slot: .quad input_system+0x200

.org 0x19000
 movsd (%rbx),%xmm0
 lea 0x38(%r12),%rdi
 movsd %xmm0,0x38(%r12)
 movsd 8(%rbx),%xmm0
 movsd %xmm0,0x40(%r12)
.org 0x1a000
