; Analyst label: clamped_vector_asin; export span 0x0042af70..0x0042afd9
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
0042af70 52                       push edx
0042af71 55                       push ebp
0042af72 89e5                     mov ebp, esp
0042af74 83ec0c                   sub esp, 0xc
0042af77 83e4f8                   and esp, 0xfffffff8
0042af7a 8b4004                   mov eax, dword ptr [eax + 4]
0042af7d 89442404                 mov dword ptr [esp + 4], eax
0042af81 d9442404                 fld dword ptr [esp + 4]
0042af85 dc1d14b75400             fcomp qword ptr [0x54b714]
0042af8b dfe0                     fnstsw ax
0042af8d 9e                       sahf 
0042af8e 7228                     jb 0x42afb8
0042af90 8b542404                 mov edx, dword ptr [esp + 4]
0042af94 81fa0000803f             cmp edx, 0x3f800000
0042af9a 7e25                     jle 0x42afc1
0042af9c c74424080000803f         mov dword ptr [esp + 8], 0x3f800000
0042afa4 8b442408                 mov eax, dword ptr [esp + 8]
0042afa8 890424                   mov dword ptr [esp], eax
0042afab d90424                   fld dword ptr [esp]
0042afae e88db01000               call 0x536040
0042afb3 89ec                     mov esp, ebp
0042afb5 5d                       pop ebp
0042afb6 5a                       pop edx
0042afb7 c3                       ret 
0042afb8 c70424000080bf           mov dword ptr [esp], 0xbf800000
0042afbf ebea                     jmp 0x42afab
0042afc1 89542408                 mov dword ptr [esp + 8], edx
0042afc5 8b442408                 mov eax, dword ptr [esp + 8]
0042afc9 890424                   mov dword ptr [esp], eax
0042afcc d90424                   fld dword ptr [esp]
0042afcf e86cb01000               call 0x536040
0042afd4 89ec                     mov esp, ebp
0042afd6 5d                       pop ebp
0042afd7 5a                       pop edx
0042afd8 c3                       ret 
