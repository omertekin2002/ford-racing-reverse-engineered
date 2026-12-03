; Analyst label: allocate_memory; export span 0x0040b6e0..0x0040b794
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
0040b6e0 55                       push ebp
0040b6e1 89e5                     mov ebp, esp
0040b6e3 51                       push ecx
0040b6e4 56                       push esi
0040b6e5 57                       push edi
0040b6e6 83ec20                   sub esp, 0x20
0040b6e9 89d6                     mov esi, edx
0040b6eb e8105effff               call 0x401500
0040b6f0 89da                     mov edx, ebx
0040b6f2 89f0                     mov eax, esi
0040b6f4 e8975affff               call 0x401190
0040b6f9 89c7                     mov edi, eax
0040b6fb 85c0                     test eax, eax
0040b6fd 7543                     jne 0x40b742
0040b6ff 8d45d4                   lea eax, [ebp - 0x2c]
0040b702 ba20000000               mov edx, 0x20
0040b707 50                       push eax
0040b708 8955d4                   mov dword ptr [ebp - 0x2c], edx
0040b70b e814791300               call 0x543024
0040b710 8b45dc                   mov eax, dword ptr [ebp - 0x24]
0040b713 8b4de0                   mov ecx, dword ptr [ebp - 0x20]
0040b716 8b5de8                   mov ebx, dword ptr [ebp - 0x18]
0040b719 29c8                     sub eax, ecx
0040b71b 8b4de4                   mov ecx, dword ptr [ebp - 0x1c]
0040b71e 29d9                     sub ecx, ebx
0040b720 ba68010000               mov edx, 0x168
0040b725 01c1                     add ecx, eax
0040b727 31db                     xor ebx, ebx
0040b729 b8a06c5400               mov eax, 0x546ca0
0040b72e e84deeffff               call 0x40a580
0040b733 51                       push ecx
0040b734 56                       push esi
0040b735 68c06c5400               push 0x546cc0
0040b73a e801efffff               call 0x40a640
0040b73f 83c40c                   add esp, 0xc
0040b742 a118a15800               mov eax, dword ptr [0x58a118]
0040b747 badd000000               mov edx, 0xdd
0040b74c 40                       inc eax
0040b74d 89f3                     mov ebx, esi
0040b74f a318a15800               mov dword ptr [0x58a118], eax
0040b754 89f8                     mov eax, edi
0040b756 e8358f1200               call 0x534690
0040b75b 89f8                     mov eax, edi
0040b75d e89e5affff               call 0x401200
0040b762 8b1520a15800             mov edx, dword ptr [0x58a120]
0040b768 01c2                     add edx, eax
0040b76a 8b0d24a15800             mov ecx, dword ptr [0x58a124]
0040b770 891520a15800             mov dword ptr [0x58a120], edx
0040b776 39ca                     cmp edx, ecx
0040b778 7f0a                     jg 0x40b784
0040b77a 89f8                     mov eax, edi
0040b77c 8d65f4                   lea esp, [ebp - 0xc]
0040b77f 5f                       pop edi
0040b780 5e                       pop esi
0040b781 59                       pop ecx
0040b782 5d                       pop ebp
0040b783 c3                       ret 
0040b784 891524a15800             mov dword ptr [0x58a124], edx
0040b78a 89f8                     mov eax, edi
0040b78c 8d65f4                   lea esp, [ebp - 0xc]
0040b78f 5f                       pop edi
0040b790 5e                       pop esi
0040b791 59                       pop ecx
0040b792 5d                       pop ebp
0040b793 c3                       ret 
