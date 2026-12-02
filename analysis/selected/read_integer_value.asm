; Analyst label: read_integer_value; export span 0x0042e610..0x0042e672
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
0042e610 53                       push ebx
0042e611 51                       push ecx
0042e612 52                       push edx
0042e613 56                       push esi
0042e614 89c1                     mov ecx, eax
0042e616 8b00                     mov eax, dword ptr [eax]
0042e618 31f6                     xor esi, esi
0042e61a 83f801                   cmp eax, 1
0042e61d 7314                     jae 0x42e633
0042e61f 85c0                     test eax, eax
0042e621 7517                     jne 0x42e63a
0042e623 89c8                     mov eax, ecx
0042e625 e856edffff               call 0x42d380
0042e62a 89c6                     mov esi, eax
0042e62c 89f0                     mov eax, esi
0042e62e 5e                       pop esi
0042e62f 5a                       pop edx
0042e630 59                       pop ecx
0042e631 5b                       pop ebx
0042e632 c3                       ret 
0042e633 762d                     jbe 0x42e662
0042e635 83f802                   cmp eax, 2
0042e638 74e9                     je 0x42e623
0042e63a ba14020000               mov edx, 0x214
0042e63f b8ecba5400               mov eax, 0x54baec
0042e644 31db                     xor ebx, ebx
0042e646 e835bffdff               call 0x40a580
0042e64b 8b11                     mov edx, dword ptr [ecx]
0042e64d 52                       push edx
0042e64e 6808bb5400               push 0x54bb08
0042e653 e8e8bffdff               call 0x40a640
0042e658 83c408                   add esp, 8
0042e65b 89f0                     mov eax, esi
0042e65d 5e                       pop esi
0042e65e 5a                       pop edx
0042e65f 59                       pop ecx
0042e660 5b                       pop ebx
0042e661 c3                       ret 
0042e662 89c8                     mov eax, ecx
0042e664 e827f5ffff               call 0x42db90
0042e669 89c6                     mov esi, eax
0042e66b 89f0                     mov eax, esi
0042e66d 5e                       pop esi
0042e66e 5a                       pop edx
0042e66f 59                       pop ecx
0042e670 5b                       pop ebx
0042e671 c3                       ret 
