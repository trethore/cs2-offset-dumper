# Synthetic module, read as data and never executed. Rebuild with:
# clang -target x86_64-pc-windows-msvc -c model.s -o model.obj
# lld-link /dll /noentry /timestamp:0 /export:CreateInterface /out:mock.pe model.obj

.text
.globl CreateInterface
CreateInterface:
 lea registrations(%rip), %rax
 ret
create_instance:
 lea instance(%rip), %rax
 ret

allocating_factory:
 sub $40,%rsp
 mov $8,%ecx
 call allocation_stub
 add $40,%rsp
 ret
allocation_stub:
 xor %eax,%eax
 ret
outside_getter:
 .byte 0x48,0x8d,0x05
 .long 0x100000
 ret
code_getter:
 lea create_instance(%rip),%rax
 ret

# Minimal instruction sequences consumed by the individual readers.
 mov buttons(%rip), %rdx
 .byte 0x48,0x85,0xd2,0x74,0,0x48,0x8b,0x02,0x48,0x85,0xc0
 lea schema_system(%rip), %r14
 .byte 0x0f,0x28,0x45,0
 mov %eax, build_number(%rip)
 lea instance(%rip), %rcx
 .byte 0xff,0x15,0,0,0,0,0x48,0x8b,0x0d
 mov %rax, instance(%rip)
 .byte 0x0f,0x57,0xc0,0x0f,0x11,0x05
 .byte 0xf2,0x42,0x0f,0x10,0x84,0x28
 .long 8
 lea instance(%rip), %rax
 .byte 0xc3,0xcc,0xcc,0xcc,0xcc,0xcc,0xcc,0xcc,0xcc,0x40,0x53,0x56,0x41,0x54
 .byte 0x4c,0x39,0xb6
 .long 16
 .byte 0x74,0,0x44,0x88,0xbe

.data
instance: .quad 0
build_number: .long 1234
registrations: .quad registration
registration: .quad allocating_factory, alloc_name, outside_registration
outside_registration: .quad outside_getter, outside_name, code_registration
code_registration: .quad code_getter, code_name, static_registration
static_registration: .quad create_instance, iface_name, 0
buttons: .quad button
button:
 .quad 0, button_name
 .zero 0x78
 .quad 0

schema_system:
 .zero 0x190
 .long 1,0
 .quad scope_ptr
 .zero 0xe0
 .long 1,0
scope_ptr: .quad scope
scope:
 .zero 8
 .asciz "client.dll"
 .org scope + 0x560
class_hash:
 .zero 0xc
 .long 3,1
 .org class_hash + 0x20
 .quad free_class
 .org class_hash + 0x70
 .quad class_node
 .org scope + 0x1dd0
enum_hash:
 .zero 0xc
 .long 1
 .org enum_hash + 0x70
 .quad enum_node
 .org enum_hash + 0x1870
class_node: .quad 0,parent_node,class_binding
parent_node: .quad 0,root_node,parent
root_node: .quad 0,0,root
free_class: .quad 0,0,class_binding,0,0,0
enum_node: .quad 0,0,enum_binding
class_binding:
 .quad 0,class_name,0,module_name
 .long 0
 .short 1,3
 .byte 8,1
 .org class_binding + 0x30
 .quad field,base_class,datamap,metadata,0,0,0,0,0
field:
 .quad field_name,field_type
 .long 24,0
 .quad 0
field_type: .quad 0,type_name
base_class: .quad 0,parent
parent:
 .quad parent,parent_name,0,module_name
 .long 32
 .short 0,0
 .byte 8,1
 .org parent+0x38
 .quad root_link
 .org parent+0x70
root_link: .quad 0,root
root:
 .quad root,root_name,0,module_name
 .org root+0x70
# The datamap chain omits Entity; it is not the schema inheritance chain.
datamap: .quad 0,0,0,root_datamap
root_datamap: .quad 0,0,root_name
metadata:
 .quad callback_tag,callback_value
 .quad variable_tag,variable_value
 .quad unknown_tag,variable_value
callback_value: .quad callback_name
variable_value: .quad field_name,type_name
enum_binding:
 .quad 0,enum_name,module_name
 .byte 1,1,0,0
 .short 3,0
 .quad members,0,0,0,0
members:
 .quad member_name,1,0,0
 .quad alias_name,1,0,0
 .quad max_name,-1,0,0
module_name: .asciz "client"
alloc_name: .asciz "Alloc001"
outside_name: .asciz "Outside001"
code_name: .asciz "Code001"
iface_name: .asciz "Example001"
button_name: .asciz "use"
class_name: .asciz "Player"
parent_name: .asciz "Entity"
root_name: .asciz "Root"
field_name: .asciz "score"
type_name: .asciz "unsigned int"
callback_tag: .asciz "MNetworkChangeCallback"
callback_name: .asciz "changed"
variable_tag: .asciz "MNetworkVarNames"
unknown_tag: .asciz "Other"
enum_name: .asciz "State"
member_name: .asciz "Ready"
alias_name: .asciz "Alias"
max_name: .asciz "Max"
.zero 256
