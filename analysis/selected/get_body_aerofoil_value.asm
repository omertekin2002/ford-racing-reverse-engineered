; Analyst label: get_body_aerofoil_value; export span 0x005142d0..0x00514303
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
005142d0 8b4024                   mov eax, dword ptr [eax + 0x24]
005142d3 85c0                     test eax, eax
005142d5 740b                     je 0x5142e2
005142d7 3b10                     cmp edx, dword ptr [eax]
005142d9 740a                     je 0x5142e5
005142db 8b4078                   mov eax, dword ptr [eax + 0x78]
005142de 85c0                     test eax, eax
005142e0 75f5                     jne 0x5142d7
005142e2 31c0                     xor eax, eax
005142e4 c3                       ret 
005142e5 83c008                   add eax, 8
005142e8 e8836cf1ff               call 0x42af70
005142ed d90588fe5700             fld dword ptr [0x57fe88]
005142f3 d9c9                     fxch st(1)
005142f5 d91b                     fstp dword ptr [ebx]
005142f7 d823                     fsub dword ptr [ebx]
005142f9 b801000000               mov eax, 1
005142fe d9e0                     fchs 
00514300 d91b                     fstp dword ptr [ebx]
00514302 c3                       ret 
