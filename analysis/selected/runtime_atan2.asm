; Analyst label: runtime_atan2; export span 0x00535fb3..0x00535fc8
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
00535fb3 d9c9                     fxch st(1)
00535fb5 f6051880590001           test byte ptr [0x598018], 1
00535fbc 7504                     jne 0x535fc2
00535fbe d9f3                     fpatan 
00535fc0 eb05                     jmp 0x535fc7
00535fc2 e88d530000               call 0x53b354
00535fc7 c3                       ret 
