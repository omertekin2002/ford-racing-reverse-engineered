/* Code that sound_calls.py puts into the running original: a log of every call that has to do with sound, the announcer as DirectMusic plays him,
   and the ends of the one-shots, by the clock of lockstep.py. No floating point: the game's x87 state must stay as it is. */
typedef unsigned u32;
typedef unsigned char u8;
typedef unsigned long long u64;

#define STDCALL __attribute__((stdcall))
#define WORDS 24
#define RECORDS (1u << 17)
#define BUFFERS 1024

/* shared with sound_calls.py and sound_calls.rs: the order counts */
struct Shared {
    u32 next;                    /* records written */
    u32 thread;                  /* of the main loop */
    u32 (*caps)(), (*format)();  /* of the sound buffers */
    u32 lines[256];              /* length of the announcer's lines, us */
} shared __attribute__((section(".shared")));

#define NOW (*(volatile u64 *)0x8fdc30) /* 100 ns, lockstep.py */

u32 records[RECORDS][WORDS] __attribute__((section(".records")));

static u32 thread(void) {
    u32 id;
    __asm__("movl %%fs:0x24, %0" : "=r"(id));
    return id;
}

static u32 micro(void) {
    u32 high = (u32)(NOW >> 32), low = (u32)NOW, q, rest;
    __asm__("divl %4" : "=a"(q), "=d"(rest) : "a"(low), "d"(high % 10), "r"(10u));
    return q;
}

/* the announcer as DirectMusic plays him (music-speech-movies.md 3.5), us */
static struct { u32 line, clock, started, start, end, known, earliest; u32 ends[16], count; } speech;

static int speaking(void) {
    return speech.started && speech.start <= speech.clock && speech.clock < speech.end;
}

static void speech_stop(void) {
    u32 i, kept = 0, end;
    if (!speech.known) return;
    end = speech.clock + 69000;
    if (speech.earliest > end) end = speech.earliest;
    speech.earliest = end + 60000;
    for (i = 0; i < speech.count; i++)
        if (speech.ends[i] < end) speech.ends[kept++] = speech.ends[i];
    speech.count = kept;
    speech.started = 0;
}

u32 speech_play_c(void) {
    speech.known = 1;
    speech_stop();
    speech.start = speech.earliest;
    speech.end = speech.start + shared.lines[speech.line & 255];
    speech.started = 1;
    if (speech.count < 16) speech.ends[speech.count++] = speech.end;
    return 1;
}
u32 speech_stop_c(void) { speech_stop(); return 1; }
u32 speech_is_playing_c(void) { return speaking(); }
u32 speech_update_c(void) {
    u32 i;
    if (speech.count && (speech.ends[0] + 9999) / 10000 * 10000 <= speech.clock) {
        for (i = 1; i < speech.count; i++) speech.ends[i - 1] = speech.ends[i];
        speech.count--;
        speech_stop();
    }
    return 1;
}

/* The buffers: which one-shots still sound by this clock. dsound.dll mixes blocks of 10 ms; a one-shot has ended as soon as the block is mixed in which its last
   frame is read (audio-effects.md 2.5). The blocks lie where those of the port's device lie: block n is mixed when the clock has passed n * 10 ms by a frame. */
static struct Buffer { u32 self, playing, looped, block, at, part, fed, frames, rate, frequency; } buffers[BUFFERS];

typedef STDCALL u32 (*Get2)(u32, void *);
typedef STDCALL u32 (*Get4)(u32, void *, u32, void *);

static void make(struct Buffer *b, u32 self) {
    u32 caps[5], format[5];
    caps[0] = 20;
    ((Get2)shared.caps)(self, caps);
    ((Get4)shared.format)(self, format, 18, 0); /* WAVEFORMATEX: format + channels, rate, bytes a second, bytes a frame + bits */
    b->self = self;
    b->playing = b->looped = b->block = b->at = b->part = b->fed = 0;
    b->rate = b->frequency = format[1];
    b->frames = caps[2] / (format[3] & 0xffff);
}

static struct Buffer *buffer(u32 self) {
    u32 i = (self >> 3) * 2654435761u >> 22, n;
    for (n = 0; n < BUFFERS && buffers[i].self && buffers[i].self != self; n++) i = (i + 1) % BUFFERS;
    if (!buffers[i].self) make(&buffers[i], self);
    return &buffers[i];
}

static u32 blocks(void) { /* mixed so far */
    u32 now = micro();
    return now < 21 ? 0 : (now - 21) / 10000 + 1;
}

static void settle(struct Buffer *b) {
    u32 end = blocks();
    for (; b->playing && b->block != end; b->block++) {
        b->part += b->frequency; /* hundredths of a frame */
        b->at += b->part / 100 + !b->fed; /* the converter reads one frame ahead */
        b->part %= 100, b->fed = 1;
        if (b->at < b->frames) continue;
        if (b->looped) b->at %= b->frames;
        else b->playing = 0, b->at = 0;
    }
}

STDCALL u32 get_status_c(u32 self, u32 *out) {
    struct Buffer *b = buffer(self);
    settle(b);
    *out = b->playing ? 1 | (b->looped ? 4 : 0) : 0;
    return 0;
}

enum { MIX = 1, CREATE, SAY, SAY_RACE, PLACE, BOOST_AT, B_PLAY = 40, B_STOP, B_POSITION, B_FREQUENCY };

/* called with a pointer to the registers of the caller: what PUSHAD and PUSHFD left, the address to return to and the stack arguments */
void on_call(u32 id, u32 *caller) {
    u32 esi = caller[2], ebx = caller[5], edx = caller[6], ecx = caller[7], eax = caller[8], ret = caller[9];
    u32 *a = caller + 10, *r, i;
    struct Buffer *b;
    if (thread() != shared.thread) return;
    if (id == MIX) speech.clock = micro();
    if (id == SAY || id == SAY_RACE) speech.line = eax;
    if (id >= B_PLAY && id <= B_FREQUENCY) {
        b = buffer(a[0]);
        settle(b);
        if (id == B_PLAY) {
            if (!b->playing) b->block = blocks();
            b->playing = 1, b->looped = a[3] & 1;
        } else if (id == B_STOP) b->playing = 0;
        else if (id == B_POSITION) b->at = 0;
        else b->frequency = a[1] ? a[1] : b->rate;
    }
    r = records[shared.next % RECORDS];
    r[0] = id, r[3] = micro();
    r[4] = ret, r[5] = eax, r[6] = edx, r[7] = ebx, r[8] = ecx;
    for (i = 0; i < 4; i++) r[9 + i] = a[i];
    if (id == PLACE || id == BOOST_AT)
        for (i = 0; i < 3; i++) r[13 + i] = ((u32 *)edx)[i], r[16 + i] = ((u32 *)ebx)[i];
    if (id == CREATE) { /* on its way out: ESI is the channel */
        a = (u32 *)esi;
        make(buffer(a[0]), a[0]);
        r[9] = a[0], r[10] = a[0x94 / 4], r[11] = a[0x70 / 4], r[12] = buffer(a[0])->frames;
        for (i = 0; i < 11; i++) r[13 + i] = a[2 + i];
    }
    shared.next++;
}
