; Analyst label: read_float_value; export span 0x0042e680..0x0042e6f8
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
0042e680 55                       push ebp
0042e681 89e5                     mov ebp, esp
0042e683 53                       push ebx
0042e684 51                       push ecx
0042e685 52                       push edx
0042e686 83ec04                   sub esp, 4
0042e689 89c1                     mov ecx, eax
0042e68b 31d2                     xor edx, edx
0042e68d 8b00                     mov eax, dword ptr [eax]
0042e68f 8955f0                   mov dword ptr [ebp - 0x10], edx
0042e692 83f801                   cmp eax, 1
0042e695 7319                     jae 0x42e6b0
0042e697 85c0                     test eax, eax
0042e699 751c                     jne 0x42e6b7
0042e69b 89c8                     mov eax, ecx
0042e69d e88eedffff               call 0x42d430
0042e6a2 d95df0                   fstp dword ptr [ebp - 0x10]
0042e6a5 d945f0                   fld dword ptr [ebp - 0x10]
0042e6a8 8d65f4                   lea esp, [ebp - 0xc]
0042e6ab 5a                       pop edx
0042e6ac 59                       pop ecx
0042e6ad 5b                       pop ebx
0042e6ae 5d                       pop ebp
0042e6af c3                       ret 
0042e6b0 7631                     jbe 0x42e6e3
0042e6b2 83f802                   cmp eax, 2
0042e6b5 74e4                     je 0x42e69b
0042e6b7 ba41020000               mov edx, 0x241
0042e6bc b8ecba5400               mov eax, 0x54baec
0042e6c1 31db                     xor ebx, ebx
0042e6c3 e8b8befdff               call 0x40a580
0042e6c8 8b19                     mov ebx, dword ptr [ecx]
0042e6ca 53                       push ebx
0042e6cb 6808bb5400               push 0x54bb08
0042e6d0 e86bbffdff               call 0x40a640
0042e6d5 83c408                   add esp, 8
0042e6d8 d945f0                   fld dword ptr [ebp - 0x10]
0042e6db 8d65f4                   lea esp, [ebp - 0xc]
0042e6de 5a                       pop edx
0042e6df 59                       pop ecx
0042e6e0 5b                       pop ebx
0042e6e1 5d                       pop ebp
0042e6e2 c3                       ret 
0042e6e3 89c8                     mov eax, ecx
0042e6e5 e8e6f4ffff               call 0x42dbd0
0042e6ea d95df0                   fstp dword ptr [ebp - 0x10]
0042e6ed d945f0                   fld dword ptr [ebp - 0x10]
0042e6f0 8d65f4                   lea esp, [ebp - 0xc]
0042e6f3 5a                       pop edx
0042e6f4 59                       pop ecx
0042e6f5 5b                       pop ebx
0042e6f6 5d                       pop ebp
0042e6f7 c3                       ret 
