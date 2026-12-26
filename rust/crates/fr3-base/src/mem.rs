//! Memory of the original as test data, and structs tied to their original offsets.
//!
//! [`Image`] is a set of memory ranges of the running original, at one or more moments ("states"). Images are made by
//! `scripts/reference/world_dump.py` from an emulator (`emu.py`, `trace.py`) or a snapshot directory. [`Loader`] reads
//! typed values from one state and translates the original's pointers into the port's indices ([`Id`]).
//!
//! The [`original!`](crate::original) macro declares a struct whose every field carries its original offset. It
//! generates loading ([`Original::load`]), bit-exact comparison with field paths ([`Field::diff`], [`differences`]) and
//! an all-zero value ([`Field::zero`]).

use crate::vec::{Mat, Vec3, Vec4, vec3};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::marker::PhantomData;
use std::ops::Range;

/// Why a value could not be read from an image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The image does not hold this memory.
    Missing {
        /// First byte wanted.
        at: u32,
        /// Number of bytes wanted.
        len: u32,
    },
    /// A pointer to something that was not registered with [`Loader::register`].
    UnknownPointer {
        /// Where the pointer is stored.
        at: u32,
        /// Its value.
        target: u32,
        /// What it should point to.
        kind: &'static str,
    },
    /// Not an image file, or no such state.
    Format(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Missing { at, len } => write!(f, "the image has no memory at {at:#x} (+{len:#x})"),
            Self::UnknownPointer { at, target, kind } => {
                write!(f, "the pointer at {at:#x} ({target:#x}) is no known {kind}")
            }
            Self::Format(s) => f.write_str(s),
        }
    }
}

impl std::error::Error for Error {}

/// Memory ranges of the original at one moment, by start address, not overlapping.
#[derive(Clone, Debug, Default)]
pub struct Image {
    segments: BTreeMap<u32, Vec<u8>>,
}

const MAGIC: &[u8; 8] = b"FR3MEM1\0";

impl Image {
    /// An image with nothing in it.
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes memory over what is there. The range may touch existing segments but must lie inside one of them or
    /// overlap none.
    pub fn write(&mut self, at: u32, bytes: &[u8]) {
        if let Some((start, seg)) = self.segments.range_mut(..=at).next_back() {
            let o = (at - start) as usize;
            if o + bytes.len() <= seg.len() {
                seg[o..o + bytes.len()].copy_from_slice(bytes);
                return;
            }
        }
        self.segments.insert(at, bytes.to_vec());
    }

    /// The bytes at an address.
    pub fn bytes(&self, at: u32, len: u32) -> Result<&[u8], Error> {
        let (start, seg) = self.segment(at).ok_or(Error::Missing { at, len })?;
        part(start, seg, at, len).ok_or(Error::Missing { at, len })
    }

    /// The last segment that begins at or before an address.
    fn segment(&self, at: u32) -> Option<(u32, &[u8])> {
        let (&start, seg) = self.segments.range(..=at).next_back()?;
        Some((start, seg))
    }

    /// Reads all states of an image file. Hundreds of them do not fit into memory together: take [`States`] for these.
    pub fn parse(file: &[u8]) -> Result<Vec<(String, Self)>, Error> {
        let mut states = Vec::new();
        Self::each(file, |name, image| states.push((name.to_owned(), image)))?;
        Ok(states)
    }

    /// Hands the states of an image file to `f` one after the other.
    pub fn each(file: &[u8], mut f: impl FnMut(&str, Self)) -> Result<(), Error> {
        let states = States::parse(file)?;
        for i in 0..states.changes.len() {
            f(&states.changes[i].0, states.at(i));
        }
        Ok(())
    }

    /// One state of an image file by name.
    pub fn state(file: &[u8], name: &str) -> Result<Self, Error> {
        States::parse(file)?.get(name)
    }

    /// Reads a snapshot directory of the reference harness (`index.json` and one file per memory range).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_snapshot_dir(dir: &std::path::Path) -> Result<Self, Error> {
        let fail = |e: std::io::Error| Error::Format(format!("{}: {e}", dir.display()));
        let mut image = Self::new();
        for e in std::fs::read_dir(dir).map_err(fail)? {
            let e = e.map_err(fail)?;
            let name = e.file_name();
            if let Ok(at) = u32::from_str_radix(&name.to_string_lossy(), 16) {
                image.segments.insert(at, std::fs::read(e.path()).map_err(fail)?);
            }
        }
        if image.segments.is_empty() {
            Err(Error::Format(format!("{}: no snapshot", dir.display())))
        } else {
            Ok(image)
        }
    }
}

/// The states of an image file, kept as they are in it: the first in full, each later one as its changes against the first.
#[derive(Clone, Debug)]
pub struct States {
    data: Vec<u8>,
    first: Image,
    changes: Vec<(String, Changes)>,
}

/// Address and place in the data of [`States`].
type Changes = Vec<(u32, Range<usize>)>;

impl States {
    /// Reads an image file.
    pub fn parse(file: &[u8]) -> Result<Self, Error> {
        let bad = |s: &str| Error::Format(format!("memory image: {s}"));
        let data = fr3_vfs::unpack_fr3_resource(file)
            .map_err(|e| bad(&e.to_string()))?
            .into_owned();
        if !data.starts_with(MAGIC) {
            return Err(bad("wrong magic"));
        }
        let mut at = MAGIC.len();
        let mut take = |n: usize| -> Result<Range<usize>, Error> {
            let range = at..at
                .checked_add(n)
                .filter(|&end| end <= data.len())
                .ok_or(bad("cut short"))?;
            at = range.end;
            Ok(range)
        };
        let number = |r: Range<usize>| u32_of(&data[r]);
        let mut changes = Vec::new();
        for _ in 0..number(take(4)?) {
            let n = number(take(4)?) as usize;
            let name = String::from_utf8_lossy(&data[take(n)?]).into_owned();
            let mut parts = Vec::new();
            for _ in 0..number(take(4)?) {
                let address = number(take(4)?);
                let n = number(take(4)?) as usize;
                parts.push((address, take(n)?));
            }
            changes.push((name, parts));
        }
        let mut states = Self {
            data,
            first: Image::new(),
            changes,
        };
        if !states.changes.is_empty() {
            states.first = states.at(0);
        }
        Ok(states)
    }

    fn at(&self, i: usize) -> Image {
        let mut image = self.first.clone();
        for (at, place) in &self.changes[i].1 {
            image.write(*at, &self.data[place.clone()]);
        }
        image
    }

    /// The names in the order of the file.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.changes.iter().map(|(name, _)| name.as_str())
    }

    /// A state by its name.
    pub fn get(&self, name: &str) -> Result<Image, Error> {
        match self.names().position(|n| n == name) {
            Some(i) => Ok(self.at(i)),
            None => Err(Error::Format(format!("the image has no state {name:?}"))),
        }
    }
}

/// The bytes `at..at + len` of a segment that begins at `start`.
fn part(start: u32, seg: &[u8], at: u32, len: u32) -> Option<&[u8]> {
    let o = at.checked_sub(start)? as usize;
    seg.get(o..o + len as usize)
}

fn u32_of(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// Reads typed values from an image and knows which pointer means which object.
pub struct Loader<'a> {
    image: &'a Image,
    ids: HashMap<(&'static str, u32), u16>,
    touched: Option<RefCell<BTreeMap<u32, u32>>>,
    /// The segment that was read last: the next read is mostly in the same one.
    last: Cell<(u32, &'a [u8])>,
}

impl<'a> Loader<'a> {
    /// A loader without any known objects.
    pub fn new(image: &'a Image) -> Self {
        Self {
            image,
            ids: HashMap::new(),
            touched: None,
            last: Cell::new((0, &[])),
        }
    }

    /// The same, but it remembers what it reads for [`Loader::touched`], which takes most of the time of a load.
    pub fn remembering(image: &'a Image) -> Self {
        Self {
            touched: Some(RefCell::default()),
            ..Self::new(image)
        }
    }

    /// Memory at an address.
    pub fn bytes(&self, at: u32, len: u32) -> Result<&'a [u8], Error> {
        let (start, seg) = self.last.get();
        let b = match part(start, seg, at, len) {
            Some(b) => b,
            None => {
                let (start, seg) = self.image.segment(at).ok_or(Error::Missing { at, len })?;
                self.last.set((start, seg));
                part(start, seg, at, len).ok_or(Error::Missing { at, len })?
            }
        };
        if let Some(touched) = &self.touched {
            let mut t = touched.borrow_mut();
            let e = t.entry(at).or_insert(len);
            *e = (*e).max(len);
        }
        Ok(b)
    }

    /// Remembers a range for [`Loader::touched`] as if it had been read, if the image has it. Structs note their whole
    /// extent, so that an image made today still holds the fields that are added tomorrow.
    pub fn note(&self, at: u32, len: u32) {
        let _ = self.bytes(at, len);
    }

    /// A value of any type at an address.
    pub fn get<T: Original>(&self, at: u32) -> Result<T, Error> {
        T::load(self, at)
    }

    /// The pointer (or plain word) at an address.
    pub fn ptr(&self, at: u32) -> Result<u32, Error> {
        self.get(at)
    }

    /// `n` values in a row.
    pub fn array<T: Original>(&self, at: u32, n: usize) -> Result<Vec<T>, Error> {
        (0..n as u32).map(|i| self.get(at + i * T::SIZE)).collect()
    }

    /// The elements of a list whose first one is behind the pointer at `head` and whose links are at offset `next`.
    pub fn linked_list<T: Original>(&self, head: u32, next: u32) -> Result<Vec<T>, Error> {
        let mut v = Vec::new();
        let mut p = self.ptr(head)?;
        while p != 0 {
            v.push(self.get(p)?);
            p = self.ptr(p + next)?;
        }
        Ok(v)
    }

    /// A string that ends with a zero byte, at most `max` bytes.
    pub fn string(&self, at: u32, max: u32) -> Result<String, Error> {
        let mut s = String::new();
        for i in 0..max {
            match self.get::<u8>(at + i)? {
                0 => break,
                c => s.push(c as char),
            }
        }
        Ok(s)
    }

    /// Declares that the object of kind `K` at address `at` has this index in the port.
    pub fn register<K: Kind>(&mut self, at: u32, id: Id<K>) {
        self.ids.insert((K::NAME, at), id.0);
    }

    /// The index of the object at address `target`, `None` when it is not registered.
    pub fn id_of<K: Kind>(&self, target: u32) -> Option<Id<K>> {
        self.ids.get(&(K::NAME, target)).map(|&i| Id::new(i as usize))
    }

    /// Every range read so far, merged: what an image must hold for the same loading to work. Empty for a loader that is not
    /// [`remembering`](Loader::remembering).
    pub fn touched(&self) -> Vec<(u32, u32)> {
        let mut out: Vec<(u32, u32)> = Vec::new();
        let Some(touched) = &self.touched else { return out };
        for (&at, &len) in touched.borrow().iter() {
            match out.last_mut() {
                Some(l) if at <= l.0 + l.1 + 16 => l.1 = l.1.max(at + len - l.0),
                _ => out.push((at, len)),
            }
        }
        out
    }
}

/// A set of objects that the original links by pointers and the port by index.
pub trait Kind {
    /// Its name, for messages.
    const NAME: &'static str;
}

/// Index of an object of kind `K`.
pub struct Id<K>(u16, PhantomData<fn() -> K>);

impl<K> Id<K> {
    /// The index `i`.
    pub const fn new(i: usize) -> Self {
        Self(i as u16, PhantomData)
    }

    /// The index as a number.
    #[inline]
    pub const fn i(self) -> usize {
        self.0 as usize
    }
}

impl<K> Clone for Id<K> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<K> Copy for Id<K> {}
impl<K> PartialEq for Id<K> {
    fn eq(&self, o: &Self) -> bool {
        self.0 == o.0
    }
}
impl<K> Eq for Id<K> {}
impl<K> PartialOrd for Id<K> {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl<K> Ord for Id<K> {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.0.cmp(&o.0)
    }
}
impl<K> std::hash::Hash for Id<K> {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.0.hash(h);
    }
}
impl<K: Kind> fmt::Debug for Id<K> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}#{}", K::NAME, self.0)
    }
}

/// Collects the differences of two values with the path of each.
#[derive(Default)]
pub struct Diff {
    path: Vec<Step>,
    /// One line per different field: `path: left right`.
    pub lines: Vec<String>,
}

enum Step {
    Name(&'static str),
    Index(usize),
}

impl Diff {
    /// Compares a named part.
    pub fn field<T: Field>(&mut self, name: &'static str, a: &T, b: &T) {
        self.path.push(Step::Name(name));
        a.diff(b, self);
        self.path.pop();
    }

    /// Compares two lists element by element, and their lengths.
    pub fn list<T: Field>(&mut self, a: &[T], b: &[T]) {
        for (i, (x, y)) in a.iter().zip(b).enumerate() {
            self.path.push(Step::Index(i));
            x.diff(y, self);
            self.path.pop();
        }
        if a.len() != b.len() {
            self.report(
                &format_args!("{} entries", a.len()),
                &format_args!("{} entries", b.len()),
            );
        }
    }

    /// Records a difference at the present path.
    pub fn report(&mut self, a: &dyn fmt::Display, b: &dyn fmt::Display) {
        let mut p = String::new();
        for s in &self.path {
            match s {
                Step::Name(n) if p.is_empty() => p.push_str(n),
                Step::Name(n) => p.extend([".", n]),
                Step::Index(i) => p.push_str(&format!("[{i}]")),
            }
        }
        self.lines.push(format!("{p}: {a} {b}"));
    }
}

/// The differences of two values, one line each: empty when every compared bit is equal.
pub fn differences<T: Field>(a: &T, b: &T) -> Vec<String> {
    let mut d = Diff::default();
    a.diff(b, &mut d);
    d.lines
}

/// Panics with the differing fields unless `got` equals `want` in every bit.
#[track_caller]
pub fn assert_same<T: Field>(got: &T, want: &T) {
    let d = differences(got, want);
    assert!(
        d.is_empty(),
        "{} fields differ (port, original):\n{}",
        d.len(),
        d[..d.len().min(40)].join("\n")
    );
}

/// A value that can be part of an [`original!`](crate::original) struct.
pub trait Field: Sized {
    /// The value of cleared memory.
    fn zero() -> Self;
    /// Compares bit by bit.
    fn diff(&self, other: &Self, d: &mut Diff);
}

/// A value with a fixed layout in the original's memory.
pub trait Original: Field {
    /// Size in bytes.
    const SIZE: u32;
    /// Reads it from an image.
    fn load(m: &Loader, at: u32) -> Result<Self, Error>;
}

macro_rules! plain {
    ($($t:ty, $n:literal, $z:expr, |$a:ident, $b:ident| $same:expr;)*) => {$(
        impl Field for $t {
            fn zero() -> Self { $z }
            fn diff(&self, other: &Self, d: &mut Diff) {
                let ($a, $b) = (self, other);
                if !$same { d.report(self, other) }
            }
        }
        impl Original for $t {
            const SIZE: u32 = $n;
            fn load(m: &Loader, at: u32) -> Result<Self, Error> {
                let mut b = [0; $n];
                b.copy_from_slice(m.bytes(at, $n)?);
                Ok(Self::from_le_bytes(b))
            }
        }
    )*};
}
plain! {
    i8, 1, 0, |a, b| a == b;
    u8, 1, 0, |a, b| a == b;
    i16, 2, 0, |a, b| a == b;
    u16, 2, 0, |a, b| a == b;
    i32, 4, 0, |a, b| a == b;
    u32, 4, 0, |a, b| a == b;
    f32, 4, 0.0, |a, b| a.to_bits() == b.to_bits();
    f64, 8, 0.0, |a, b| a.to_bits() == b.to_bits();
}

impl<T: Field, const N: usize> Field for [T; N] {
    fn zero() -> Self {
        std::array::from_fn(|_| T::zero())
    }
    fn diff(&self, other: &Self, d: &mut Diff) {
        d.list(self, other);
    }
}

impl<T: Original, const N: usize> Original for [T; N] {
    const SIZE: u32 = T::SIZE * N as u32;
    fn load(m: &Loader, at: u32) -> Result<Self, Error> {
        let mut v = m.array::<T>(at, N)?.into_iter();
        Ok(std::array::from_fn(|_| v.next().expect("N values were read")))
    }
}

impl<T: Field> Field for Vec<T> {
    fn zero() -> Self {
        Self::new()
    }
    fn diff(&self, other: &Self, d: &mut Diff) {
        d.list(self, other);
    }
}

impl<T: Field> Field for Option<Box<T>> {
    fn zero() -> Self {
        None
    }
    fn diff(&self, other: &Self, d: &mut Diff) {
        match (self, other) {
            (Some(a), Some(b)) => a.diff(b, d),
            (None, None) => {}
            _ => d.report(&present(self.is_some()), &present(other.is_some())),
        }
    }
}

/// A pointer to a value of its own, or null.
impl<T: Original> Original for Option<Box<T>> {
    const SIZE: u32 = 4;
    fn load(m: &Loader, at: u32) -> Result<Self, Error> {
        match m.ptr(at)? {
            0 => Ok(None),
            p => T::load(m, p).map(|v| Some(Box::new(v))),
        }
    }
}

fn present(x: bool) -> &'static str {
    if x { "present" } else { "absent" }
}

impl<K: Kind> Field for Option<Id<K>> {
    fn zero() -> Self {
        None
    }
    fn diff(&self, other: &Self, d: &mut Diff) {
        if self != other {
            d.report(&format_args!("{self:?}"), &format_args!("{other:?}"));
        }
    }
}

/// A pointer to a registered object, or null.
impl<K: Kind> Original for Option<Id<K>> {
    const SIZE: u32 = 4;
    fn load(m: &Loader, at: u32) -> Result<Self, Error> {
        match m.ptr(at)? {
            0 => Ok(None),
            target => m.id_of(target).map(Some).ok_or(Error::UnknownPointer {
                at,
                target,
                kind: K::NAME,
            }),
        }
    }
}

impl Field for String {
    fn zero() -> Self {
        Self::new()
    }
    fn diff(&self, other: &Self, d: &mut Diff) {
        if self != other {
            d.report(self, other);
        }
    }
}

impl Field for bool {
    fn zero() -> Self {
        false
    }
    fn diff(&self, other: &Self, d: &mut Diff) {
        if self != other {
            d.report(self, other);
        }
    }
}

/// A raw pointer or handle that the port replaces by something else: loaded for information, never compared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Raw(pub u32);

impl Field for Raw {
    fn zero() -> Self {
        Self(0)
    }
    fn diff(&self, _: &Self, _: &mut Diff) {}
}

impl Original for Raw {
    const SIZE: u32 = 4;
    fn load(m: &Loader, at: u32) -> Result<Self, Error> {
        m.ptr(at).map(Self)
    }
}

impl Field for Vec3 {
    fn zero() -> Self {
        Self::ZERO
    }
    fn diff(&self, other: &Self, d: &mut Diff) {
        d.list(&[self.x, self.y, self.z], &[other.x, other.y, other.z]);
    }
}

/// Three numbers. A 16-byte cell is declared as a `Vec3` too: its fourth number has no meaning.
impl Original for Vec3 {
    const SIZE: u32 = 12;
    fn load(m: &Loader, at: u32) -> Result<Self, Error> {
        m.get(at).map(|[x, y, z]: [f32; 3]| vec3(x, y, z))
    }
}

impl Field for Vec4 {
    fn zero() -> Self {
        Self::default()
    }
    fn diff(&self, other: &Self, d: &mut Diff) {
        d.list(&[self.x, self.y, self.z, self.w], &[other.x, other.y, other.z, other.w]);
    }
}

impl Original for Vec4 {
    const SIZE: u32 = 16;
    fn load(m: &Loader, at: u32) -> Result<Self, Error> {
        m.get(at).map(|[x, y, z, w]: [f32; 4]| Self { x, y, z, w })
    }
}

/// Arrays of 16-byte cells whose fourth number has no meaning.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cell16(pub Vec3);

impl Field for Cell16 {
    fn zero() -> Self {
        Self(Vec3::ZERO)
    }
    fn diff(&self, other: &Self, d: &mut Diff) {
        self.0.diff(&other.0, d);
    }
}

impl Original for Cell16 {
    const SIZE: u32 = 16;
    fn load(m: &Loader, at: u32) -> Result<Self, Error> {
        m.get(at).map(Self)
    }
}

impl std::ops::Deref for Cell16 {
    type Target = Vec3;
    fn deref(&self) -> &Vec3 {
        &self.0
    }
}

impl std::ops::DerefMut for Cell16 {
    fn deref_mut(&mut self) -> &mut Vec3 {
        &mut self.0
    }
}

impl From<Vec3> for Cell16 {
    fn from(v: Vec3) -> Self {
        Self(v)
    }
}

impl Field for Mat {
    fn zero() -> Self {
        Self::ZERO
    }
    fn diff(&self, other: &Self, d: &mut Diff) {
        d.field("right", &self.right, &other.right);
        d.field("up", &self.up, &other.up);
        d.field("forward", &self.forward, &other.forward);
        d.field("pos", &self.pos, &other.pos);
    }
}

/// A 4x4 matrix with rows 16 bytes apart; the fourth column is not read.
impl Original for Mat {
    const SIZE: u32 = 64;
    fn load(m: &Loader, at: u32) -> Result<Self, Error> {
        let [right, up, forward, pos] = m.get::<[Cell16; 4]>(at)?.map(|c| c.0);
        Ok(Self {
            right,
            up,
            forward,
            pos,
        })
    }
}

/// Declares structs whose fields carry their offsets in the original.
///
/// ```
/// use fr3_base::{original, Vec3};
/// original! {
///     /// Something of the original (0x123450).
///     pub struct Thing: 0x40 {
///         /// How heavy it is, kg.
///         0x10 mass: f32,
///         0x20 position: Vec3,
///         /// Read by hand: `at` is the address of the struct.
///         0x30 tail: Vec<u8> = |m, at| m.array(m.ptr(at + 0x30)?, m.ptr(at + 0x34)? as usize),
///         ;
///         /// State that only the port has, with its start value. Not compared.
///         cache: Option<usize> = None,
///     }
/// }
/// ```
///
/// The struct gets `Clone`, `Debug`, [`Field`](crate::mem::Field) and [`Original`](crate::mem::Original). A plain field
/// must lie inside the struct; that is checked when the crate is compiled.
#[macro_export]
macro_rules! original {
    ($(
        $(#[$sm:meta])*
        pub struct $name:ident: $size:literal {
            $( $(#[$fm:meta])* $off:literal $f:ident: $t:ty $(= $load:expr)?, )*
            $( ; $( $(#[$pm:meta])* $p:ident: $pt:ty = $init:expr, )* )?
        }
    )*) => {$(
        $(#[$sm])*
        #[derive(Clone, Debug)]
        pub struct $name {
            $( $(#[$fm])* pub $f: $t, )*
            $($( $(#[$pm])* pub $p: $pt, )*)?
        }

        impl $crate::mem::Field for $name {
            fn zero() -> Self {
                Self {
                    $( $f: <$t as $crate::mem::Field>::zero(), )*
                    $($( $p: $init, )*)?
                }
            }
            fn diff(&self, other: &Self, d: &mut $crate::mem::Diff) {
                $( d.field(stringify!($f), &self.$f, &other.$f); )*
            }
        }

        impl $crate::mem::Original for $name {
            const SIZE: u32 = $size;
            #[allow(clippy::int_plus_one)]
            fn load(m: &$crate::mem::Loader, at: u32) -> Result<Self, $crate::mem::Error> {
                m.note(at, $size);
                Ok(Self {
                    $( $f: $crate::original!(@load m, at, $size, $off, $t $(, $load)?), )*
                    $($( $p: $init, )*)?
                })
            }
        }
    )*};
    (@load $m:ident, $at:ident, $size:literal, $off:literal, $t:ty) => {{
        const { assert!($off + <$t as $crate::mem::Original>::SIZE <= $size, "field outside its struct") };
        <$t as $crate::mem::Original>::load($m, $at + $off)?
    }};
    (@load $m:ident, $at:ident, $size:literal, $off:literal, $t:ty, $load:expr) => {{
        let f: fn(&$crate::mem::Loader, u32) -> Result<$t, $crate::mem::Error> = $load;
        f($m, $at)?
    }};
}

/// Ties the variants of an enum to code addresses of the original, for fields that hold a function pointer there.
#[macro_export]
macro_rules! code_enum {
    ($t:ident { $($v:ident = $a:literal),* $(,)? }) => {
        impl $crate::mem::Field for $t {
            fn zero() -> Self {
                Self::default()
            }
            fn diff(&self, other: &Self, d: &mut $crate::mem::Diff) {
                if self != other {
                    d.report(&format_args!("{self:?}"), &format_args!("{other:?}"));
                }
            }
        }
        impl $crate::mem::Original for $t {
            const SIZE: u32 = 4;
            fn load(m: &$crate::mem::Loader, at: u32) -> Result<Self, $crate::mem::Error> {
                match m.ptr(at)? {
                    $( $a => Ok(Self::$v), )*
                    target => Err($crate::mem::Error::UnknownPointer { at, target, kind: stringify!($t) }),
                }
            }
        }
    };
}
