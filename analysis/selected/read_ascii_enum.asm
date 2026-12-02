; Analyst label: read_ascii_enum; export span 0x0042d950..0x0042da50
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
0042d950 55                       push ebp
0042d951 89e5                     mov ebp, esp
0042d953 51                       push ecx
0042d954 56                       push esi
0042d955 57                       push edi
0042d956 81ec0c010000             sub esp, 0x10c
0042d95c 89c7                     mov edi, eax
0042d95e 8955ec                   mov dword ptr [ebp - 0x14], edx
0042d961 895df0                   mov dword ptr [ebp - 0x10], ebx
0042d964 e857f6ffff               call 0x42cfc0
0042d969 bb00010000               mov ebx, 0x100
0042d96e 8d85e8feffff             lea eax, [ebp - 0x118]
0042d974 31d2                     xor edx, edx
0042d976 e8156d1000               call 0x534690
0042d97b 31f6                     xor esi, esi
0042d97d ba02000000               mov edx, 2
0042d982 8d45e8                   lea eax, [ebp - 0x18]
0042d985 8b5f04                   mov ebx, dword ptr [edi + 4]
0042d988 31c9                     xor ecx, ecx
0042d98a e82140fdff               call 0x4019b0
0042d98f 31c0                     xor eax, eax
0042d991 8a45e8                   mov al, byte ptr [ebp - 0x18]
0042d994 e8a7f6ffff               call 0x42d040
0042d999 85c0                     test eax, eax
0042d99b 7432                     je 0x42d9cf
0042d99d 85c9                     test ecx, ecx
0042d99f 0f8e6a000000             jle 0x42da0f
0042d9a5 8b55ec                   mov edx, dword ptr [ebp - 0x14]
0042d9a8 8d0cb500000000           lea ecx, [esi*4]
0042d9af 8b5df0                   mov ebx, dword ptr [ebp - 0x10]
0042d9b2 01d1                     add ecx, edx
0042d9b4 39de                     cmp esi, ebx
0042d9b6 7d5a                     jge 0x42da12
0042d9b8 8d85e8feffff             lea eax, [ebp - 0x118]
0042d9be 8b11                     mov edx, dword ptr [ecx]
0042d9c0 e8fb861000               call 0x5360c0
0042d9c5 85c0                     test eax, eax
0042d9c7 7449                     je 0x42da12
0042d9c9 46                       inc esi
0042d9ca 83c104                   add ecx, 4
0042d9cd ebe5                     jmp 0x42d9b4
0042d9cf 41                       inc ecx
0042d9d0 8a45e8                   mov al, byte ptr [ebp - 0x18]
0042d9d3 888429e7feffff           mov byte ptr [ecx + ebp - 0x119], al
0042d9da 81f900010000             cmp ecx, 0x100
0042d9e0 770d                     ja 0x42d9ef
0042d9e2 ba02000000               mov edx, 2
0042d9e7 8d45e8                   lea eax, [ebp - 0x18]
0042d9ea 8b5f04                   mov ebx, dword ptr [edi + 4]
0042d9ed eb9b                     jmp 0x42d98a
0042d9ef ba1c030000               mov edx, 0x31c
0042d9f4 b8dcb75400               mov eax, 0x54b7dc
0042d9f9 31db                     xor ebx, ebx
0042d9fb e880cbfdff               call 0x40a580
0042da00 6808b95400               push 0x54b908
0042da05 e836ccfdff               call 0x40a640
0042da0a 83c404                   add esp, 4
0042da0d ebd3                     jmp 0x42d9e2
0042da0f 8b75f0                   mov esi, dword ptr [ebp - 0x10]
0042da12 3b75f0                   cmp esi, dword ptr [ebp - 0x10]
0042da15 7d0a                     jge 0x42da21
0042da17 89f0                     mov eax, esi
0042da19 8d65f4                   lea esp, [ebp - 0xc]
0042da1c 5f                       pop edi
0042da1d 5e                       pop esi
0042da1e 59                       pop ecx
0042da1f 5d                       pop ebp
0042da20 c3                       ret 
0042da21 ba35030000               mov edx, 0x335
0042da26 b8dcb75400               mov eax, 0x54b7dc
0042da2b 31db                     xor ebx, ebx
0042da2d e84ecbfdff               call 0x40a580
0042da32 8d85e8feffff             lea eax, [ebp - 0x118]
0042da38 50                       push eax
0042da39 6820b95400               push 0x54b920
0042da3e e8fdcbfdff               call 0x40a640
0042da43 83c408                   add esp, 8
0042da46 89f0                     mov eax, esi
0042da48 8d65f4                   lea esp, [ebp - 0xc]
0042da4b 5f                       pop edi
0042da4c 5e                       pop esi
0042da4d 59                       pop ecx
0042da4e 5d                       pop ebp
0042da4f c3                       ret 
