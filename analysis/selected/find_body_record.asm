; Analyst label: find_body_record; export span 0x005202b0..0x005202e8
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
005202b0 53                       push ebx
005202b1 51                       push ecx
005202b2 52                       push edx
005202b3 56                       push esi
005202b4 89c3                     mov ebx, eax
005202b6 a1b0735900               mov eax, dword ptr [0x5973b0]
005202bb 8b4810                   mov ecx, dword ptr [eax + 0x10]
005202be 85c9                     test ecx, ecx
005202c0 7418                     je 0x5202da
005202c2 8d7120                   lea esi, [ecx + 0x20]
005202c5 89da                     mov edx, ebx
005202c7 8d4121                   lea eax, [ecx + 0x21]
005202ca e8b1460100               call 0x534980
005202cf 85c0                     test eax, eax
005202d1 740e                     je 0x5202e1
005202d3 8b4910                   mov ecx, dword ptr [ecx + 0x10]
005202d6 85c9                     test ecx, ecx
005202d8 75e8                     jne 0x5202c2
005202da 31c0                     xor eax, eax
005202dc 5e                       pop esi
005202dd 5a                       pop edx
005202de 59                       pop ecx
005202df 5b                       pop ebx
005202e0 c3                       ret 
005202e1 89f0                     mov eax, esi
005202e3 5e                       pop esi
005202e4 5a                       pop edx
005202e5 59                       pop ecx
005202e6 5b                       pop ebx
005202e7 c3                       ret 
