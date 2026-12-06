; Analyst label: runtime_checked_sqrt; export span 0x0053b3ba..0x0053b3ef
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
0053b3ba 55                       push ebp
0053b3bb 89e5                     mov ebp, esp
0053b3bd d9e4                     ftst 
0053b3bf 83ec10                   sub esp, 0x10
0053b3c2 9b                       wait 
0053b3c3 dd7df8                   fnstsw word ptr [ebp - 8]
0053b3c6 9b                       wait 
0053b3c7 668745f8                 xchg word ptr [ebp - 8], ax
0053b3cb 9e                       sahf 
0053b3cc 7319                     jae 0x53b3e7
0053b3ce dd5df0                   fstp qword ptr [ebp - 0x10]
0053b3d1 8b45f8                   mov eax, dword ptr [ebp - 8]
0053b3d4 3c03                     cmp al, 3
0053b3d6 7403                     je 0x53b3db
0053b3d8 dd5df0                   fstp qword ptr [ebp - 0x10]
0053b3db 8955fc                   mov dword ptr [ebp - 4], edx
0053b3de e8f0330000               call 0x53e7d3
0053b3e3 b001                     mov al, 1
0053b3e5 eb04                     jmp 0x53b3eb
0053b3e7 d9fa                     fsqrt 
0053b3e9 b000                     mov al, 0
0053b3eb 89ec                     mov esp, ebp
0053b3ed 5d                       pop ebp
0053b3ee c3                       ret 
