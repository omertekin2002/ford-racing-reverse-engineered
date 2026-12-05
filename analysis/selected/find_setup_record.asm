; Analyst label: find_setup_record; export span 0x00524ae0..0x00524b17
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
00524ae0 53                       push ebx
00524ae1 51                       push ecx
00524ae2 52                       push edx
00524ae3 56                       push esi
00524ae4 89c6                     mov esi, eax
00524ae6 a14c785900               mov eax, dword ptr [0x59784c]
00524aeb 8b4810                   mov ecx, dword ptr [eax + 0x10]
00524aee 85c9                     test ecx, ecx
00524af0 7417                     je 0x524b09
00524af2 8d5920                   lea ebx, [ecx + 0x20]
00524af5 89f2                     mov edx, esi
00524af7 89d8                     mov eax, ebx
00524af9 e882fe0000               call 0x534980
00524afe 85c0                     test eax, eax
00524b00 740e                     je 0x524b10
00524b02 8b4910                   mov ecx, dword ptr [ecx + 0x10]
00524b05 85c9                     test ecx, ecx
00524b07 75e9                     jne 0x524af2
00524b09 31c0                     xor eax, eax
00524b0b 5e                       pop esi
00524b0c 5a                       pop edx
00524b0d 59                       pop ecx
00524b0e 5b                       pop ebx
00524b0f c3                       ret 
00524b10 89d8                     mov eax, ebx
00524b12 5e                       pop esi
00524b13 5a                       pop edx
00524b14 59                       pop ecx
00524b15 5b                       pop ebx
00524b16 c3                       ret 
