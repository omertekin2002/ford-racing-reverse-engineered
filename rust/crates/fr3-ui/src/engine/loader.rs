//! The background loader of files (`ui-engine.md` 12.1). It has no thread: each pass of the main loop does one thing, it opens the first file of the
//! queue or reads it. The time that a disk needs for it is not reproduced, the passes are.

use std::collections::VecDeque;

/// Files of a model set (0x438900).
pub const MODEL_SET: u32 = 5;

/// Files that were asked for together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    first: u32,
    count: u32,
}

#[derive(Clone, Copy, Debug)]
struct File {
    number: u32,
    /// +108.
    open: bool,
    /// +110: nobody wants it any more.
    dropped: bool,
}

/// The queue (0x5a8f24, 0x5a8f20).
#[derive(Clone, Debug, Default)]
pub struct Loader {
    queue: VecDeque<File>,
    next: u32,
}

impl Loader {
    /// 0x408960 for each file. The first one of an empty queue is opened at once.
    pub fn request(&mut self, count: u32) -> Request {
        let first = self.next;
        for number in first..first + count {
            let open = self.queue.is_empty();
            self.queue.push_back(File {
                number,
                open,
                dropped: false,
            });
        }
        self.next += count;
        Request { first, count }
    }

    /// 0x408bd0: a pass. Only the main loop lets it `open` files.
    pub fn step(&mut self, open: bool) {
        match self.queue.front_mut() {
            // read, or let go of
            Some(file) if file.open => {
                self.queue.pop_front();
            }
            Some(file) => file.open = open,
            None => {}
        }
    }

    /// 0x408b60 for each file that is not there yet. One that is open already takes its pass all the same.
    pub fn cancel(&mut self, request: Request) {
        for file in &mut self.queue {
            file.dropped |= request.has(file.number);
        }
        self.queue.retain(|f| f.open || !f.dropped);
    }

    /// Whether all files are there (0x438ab0).
    pub fn is_loaded(&self, request: Request) -> bool {
        !self.queue.iter().any(|f| request.has(f.number))
    }

    /// Files in the queue, for the tests.
    #[cfg(test)]
    pub(crate) fn waiting(&self) -> usize {
        self.queue.len()
    }

    /// 0x408af0.
    pub fn is_idle(&self) -> bool {
        self.queue.is_empty()
    }
}

impl Request {
    fn has(self, number: u32) -> bool {
        (self.first..self.first + self.count).contains(&number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Passes until a request is there.
    fn passes(loader: &mut Loader, request: Request) -> u32 {
        (1..)
            .find(|_| {
                loader.step(true);
                loader.is_loaded(request)
            })
            .unwrap()
    }

    /// The numbers of `ui_loader_vectors.py`.
    #[test]
    fn passes_like_the_original() {
        let text = include_str!("../../tests/data/ui_loader.txt");
        let (mut loader, mut requests, mut lines) = (Loader::default(), Vec::new(), 0);
        for line in text.lines() {
            let f: Vec<&str> = line.split(' ').collect();
            let number = |i: usize| f[i].parse::<usize>().unwrap();
            match f[0] {
                "new" => (loader, requests) = (Loader::default(), Vec::new()),
                "set" => requests.push(loader.request(MODEL_SET)),
                "file" => requests.push(loader.request(1)),
                "drop" => loader.cancel(requests[number(1)]),
                "step" => {
                    loader.step(f[1] == "1");
                    let ours = requests
                        .iter()
                        .map(|&r| char::from(b'0' + u8::from(loader.is_loaded(r))));
                    // what was dropped is never there in the original; nobody asks here
                    let same = f[3].chars().zip(ours).all(|(a, b)| a == 'x' || a == b);
                    assert!(
                        same && f[3].len() == requests.len() && u8::from(loader.is_idle()).to_string() == f[2],
                        "{line}"
                    );
                    lines += 1;
                }
                _ => panic!("{line}"),
            }
        }
        assert!(lines > 500, "{lines}");
    }

    #[test]
    fn a_model_takes_nine_passes_and_the_next_ten_more() {
        let mut loader = Loader::default();
        let (car, token) = (loader.request(MODEL_SET), loader.request(MODEL_SET));
        assert_eq!(passes(&mut loader, car), 9);
        assert_eq!(passes(&mut loader, token), 10);
        assert!(loader.is_idle());
    }
}
