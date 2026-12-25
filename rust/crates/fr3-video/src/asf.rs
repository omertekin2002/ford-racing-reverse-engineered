//! The ASF container: headers, streams, packets, and the payloads of the packets put together again.
//!
//! The structure is the one of Microsoft's "Advanced Systems Format (ASF) Specification". Everything is little endian.

use std::ops::Range;

use crate::Error;

type Guid = [u8; 16];

const HEADER: Guid = guid(
    0x75b22630,
    0x668e,
    0x11cf,
    [0xa6, 0xd9, 0x00, 0xaa, 0x00, 0x62, 0xce, 0x6c],
);
const DATA: Guid = guid(
    0x75b22636,
    0x668e,
    0x11cf,
    [0xa6, 0xd9, 0x00, 0xaa, 0x00, 0x62, 0xce, 0x6c],
);
const FILE_PROPERTIES: Guid = guid(
    0x8cabdca1,
    0xa947,
    0x11cf,
    [0x8e, 0xe4, 0x00, 0xc0, 0x0c, 0x20, 0x53, 0x65],
);
const STREAM_PROPERTIES: Guid = guid(
    0xb7dc0791,
    0xa9b7,
    0x11cf,
    [0x8e, 0xe6, 0x00, 0xc0, 0x0c, 0x20, 0x53, 0x65],
);
const AUDIO: Guid = guid(
    0xf8699e40,
    0x5b4d,
    0x11cf,
    [0xa8, 0xfd, 0x00, 0x80, 0x5f, 0x5c, 0x44, 0x2b],
);
const VIDEO: Guid = guid(
    0xbc19efc0,
    0x5b4d,
    0x11cf,
    [0xa8, 0xfd, 0x00, 0x80, 0x5f, 0x5c, 0x44, 0x2b],
);

/// A GUID in the byte order of the file.
const fn guid(a: u32, b: u16, c: u16, d: [u8; 8]) -> Guid {
    let (a, b, c) = (a.to_le_bytes(), b.to_le_bytes(), c.to_le_bytes());
    [
        a[0], a[1], a[2], a[3], b[0], b[1], c[0], c[1], d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7],
    ]
}

/// What a stream holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Video {
        codec: [u8; 4],
        width: u32,
        height: u32,
        extra: Vec<u8>,
    },
    Audio {
        /// The format tag of `WAVEFORMATEX`.
        codec: u16,
        channels: u16,
        rate: u32,
        bytes_per_second: u32,
        block: usize,
        extra: Vec<u8>,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct Stream {
    number: u8,
    pub(crate) format: Format,
    /// Everything in the stream, in order.
    pub(crate) objects: Vec<Object>,
}

/// A media object: one picture, or some blocks of sound.
#[derive(Clone, Debug)]
pub(crate) struct Object {
    /// Presentation time from the start of the film, ms.
    pub(crate) time_ms: u32,
    pub(crate) size: usize,
    pieces: Vec<Range<usize>>,
}

/// An opened file. The data stays packed; [`Asf::read`] puts one object together.
#[derive(Clone, Debug)]
pub(crate) struct Asf {
    file: Vec<u8>,
    pub(crate) streams: Vec<Stream>,
}

/// Reads numbers from a part of the file.
struct Cursor<'a> {
    file: &'a [u8],
    position: usize,
    end: usize,
}

impl<'a> Cursor<'a> {
    fn new(file: &'a [u8], range: Range<usize>) -> Self {
        Self {
            file,
            position: range.start,
            end: range.end.min(file.len()),
        }
    }

    fn left(&self) -> usize {
        self.end.saturating_sub(self.position)
    }

    fn bytes(&mut self, count: usize) -> Result<&'a [u8], Error> {
        if count > self.left() {
            return Err(Error::new("the ASF file is cut off"));
        }
        self.position += count;
        Ok(&self.file[self.position - count..self.position])
    }

    fn number(&mut self, bytes: usize) -> Result<u64, Error> {
        Ok(self
            .bytes(bytes)?
            .iter()
            .rev()
            .fold(0, |value, &byte| value << 8 | u64::from(byte)))
    }

    fn u8(&mut self) -> Result<u8, Error> {
        Ok(self.number(1)? as u8)
    }

    fn u16(&mut self) -> Result<u16, Error> {
        Ok(self.number(2)? as u16)
    }

    fn u32(&mut self) -> Result<u32, Error> {
        Ok(self.number(4)? as u32)
    }

    /// A field whose length type is the two low bits of `kind`: absent, a byte, a word or a double word.
    fn sized(&mut self, kind: u8) -> Result<Option<usize>, Error> {
        match kind & 3 {
            0 => Ok(None),
            kind => Ok(Some(self.number([0, 1, 2, 4][usize::from(kind)])? as usize)),
        }
    }

    fn guid(&mut self) -> Result<Guid, Error> {
        Ok(self.bytes(16)?.try_into().expect("16 bytes"))
    }

    /// GUID of the object here and the range of its contents. A size beyond the file (a live recording) means up to its end.
    fn object(&mut self) -> Result<(Guid, Range<usize>), Error> {
        let start = self.position;
        let guid = self.guid()?;
        let size = self.number(8)?;
        if size < 24 {
            return Err(Error::new("an ASF object is too small"));
        }
        let end = usize::try_from(size)
            .ok()
            .and_then(|size| start.checked_add(size))
            .unwrap_or(self.end);
        let contents = self.position..end.min(self.end);
        self.position = contents.end;
        Ok((guid, contents))
    }
}

impl Asf {
    /// Reads the headers and finds every object of every stream.
    pub(crate) fn open(file: Vec<u8>) -> Result<Self, Error> {
        let mut top = Cursor::new(&file, 0..file.len());
        let (guid, contents) = top.object()?;
        if guid != HEADER {
            return Err(Error::new("not an ASF file"));
        }
        let (mut streams, mut preroll, mut packet_size) = (Vec::new(), 0, 0);
        let mut header = Cursor::new(&file, contents);
        header.bytes(6)?;
        while header.left() >= 24 {
            let (guid, contents) = header.object()?;
            let mut object = Cursor::new(&file, contents);
            if guid == FILE_PROPERTIES {
                object.bytes(56)?;
                preroll = object.number(8)?;
                object.bytes(4)?;
                packet_size = object.u32()? as usize;
            } else if guid == STREAM_PROPERTIES {
                streams.extend(stream_properties(&mut object)?);
            }
        }
        let mut data = loop {
            let start = top.position;
            let (guid, contents) = top.object()?;
            if guid == DATA {
                // A live recording has an empty data object that goes on to the end of the file.
                let end = if contents.len() < 26 + packet_size {
                    file.len()
                } else {
                    contents.end
                };
                break Cursor::new(&file, start + 50..end);
            }
        };
        if packet_size == 0 {
            return Err(Error::new("the ASF file has no packet size"));
        }
        while data.left() >= packet_size {
            let packet = data.position..data.position + packet_size;
            data.position = packet.end;
            read_packet(&mut Cursor::new(&file, packet), preroll as u32, &mut streams)?;
        }
        for stream in &mut streams {
            // An object whose end is missing cannot be decoded.
            stream
                .objects
                .retain(|object| object.size == object.pieces.iter().map(Range::len).sum());
        }
        Ok(Self { file, streams })
    }

    /// The data of one object.
    pub(crate) fn read(&self, object: &Object) -> Vec<u8> {
        object
            .pieces
            .iter()
            .flat_map(|piece| &self.file[piece.clone()])
            .copied()
            .collect()
    }
}

/// A Stream Properties Object, `None` if it is neither video nor audio.
fn stream_properties(object: &mut Cursor) -> Result<Option<Stream>, Error> {
    let kind = object.guid()?;
    object.bytes(16 + 8)?; // error correction type, time offset
    let (specific, _) = (object.u32()?, object.u32()?);
    let number = (object.u16()? & 0x7f) as u8;
    object.bytes(4)?;
    let error_correction = object.position + specific as usize;
    let format = if kind == VIDEO {
        let (width, height) = (object.u32()?, object.u32()?);
        object.bytes(3)?; // flags, size of the BITMAPINFOHEADER
        let info = object.bytes(40)?;
        let extra = object.bytes((specific as usize).saturating_sub(51))?.to_vec();
        Format::Video {
            codec: info[16..20].try_into().expect("4 bytes"),
            width,
            height,
            extra,
        }
    } else if kind == AUDIO {
        let (codec, channels, rate, bytes_per_second) = (object.u16()?, object.u16()?, object.u32()?, object.u32()?);
        let block = usize::from(object.u16()?);
        object.u16()?; // bits per sample
        let size = usize::from(object.u16()?);
        let extra = object.bytes(size)?.to_vec();
        // Audio spread: blocks mixed over several objects. No file of the game has it.
        if Cursor::new(object.file, error_correction..object.end)
            .u8()
            .is_ok_and(|span| span > 1)
        {
            return Err(Error::new("spread audio is not supported"));
        }
        Format::Audio {
            codec,
            channels,
            rate,
            bytes_per_second,
            block,
            extra,
        }
    } else {
        return Ok(None);
    };
    Ok(Some(Stream {
        number,
        format,
        objects: Vec::new(),
    }))
}

/// Adds the payloads of a data packet to the objects of their streams.
fn read_packet(packet: &mut Cursor, preroll: u32, streams: &mut [Stream]) -> Result<(), Error> {
    let start = packet.position;
    let mut flags = packet.u8()?;
    if flags & 0x80 != 0 {
        packet.bytes(usize::from(flags & 0x0f))?; // error correction data
        flags = packet.u8()?;
    }
    let property = packet.u8()?;
    let length = packet.sized(flags >> 5)?;
    packet.sized(flags >> 1)?; // sequence
    let padding = packet.sized(flags >> 3)?.unwrap_or(0);
    packet.bytes(4 + 2)?; // send time, duration
    // A packet with a length of its own is padded to the full size with bytes that `padding` does not count.
    let end = length.map_or(packet.end, |length| packet.end.min(start + length));
    packet.end = end.saturating_sub(padding);
    let (count, size_kind) = if flags & 1 != 0 {
        let segments = packet.u8()?;
        (segments & 0x3f, segments >> 6)
    } else {
        (1, 0)
    };
    for _ in 0..count {
        let number = packet.u8()? & 0x7f;
        packet.sized(property >> 4)?; // number of the object
        let offset = packet.sized(property >> 2)?.unwrap_or(0);
        let replicated = packet.sized(property)?.unwrap_or(0);
        let replicated = packet.bytes(replicated)?;
        let size = if flags & 1 != 0 {
            packet.sized(size_kind)?.unwrap_or(0)
        } else {
            packet.left()
        };
        let payload = packet.position..packet.position + size;
        packet.bytes(size)?;
        let Some(stream) = streams.iter_mut().find(|stream| stream.number == number) else {
            continue;
        };
        if let [delta] = *replicated {
            // Several small objects in one payload; the offset field is the time of the first.
            let mut group = Cursor::new(packet.file, payload);
            let mut time = offset as u32;
            while group.left() > 0 {
                let size = usize::from(group.u8()?);
                let piece = group.position..group.position + size;
                group.bytes(size)?;
                stream.objects.push(Object {
                    time_ms: time.saturating_sub(preroll),
                    size,
                    pieces: vec![piece],
                });
                time += u32::from(delta);
            }
        } else if offset == 0 {
            if replicated.len() < 8 {
                return Err(Error::new("an ASF payload has no size and time"));
            }
            let word = |at: usize| u32::from_le_bytes(replicated[at..at + 4].try_into().expect("4 bytes"));
            stream.objects.push(Object {
                time_ms: word(4).saturating_sub(preroll),
                size: word(0) as usize,
                pieces: vec![payload],
            });
        } else if let Some(object) = stream.objects.last_mut() {
            object.pieces.push(payload);
        }
    }
    Ok(())
}
