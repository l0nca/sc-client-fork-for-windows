pub(super) struct Queue {
    pub tracks: Vec<String>,
    pub current: Option<usize>,
    pub shuffled: bool,
    order: Vec<usize>,
}

impl Queue {
    pub fn new(tracks: Vec<String>) -> Self {
        Self {
            order: (0..tracks.len()).collect(),
            tracks,
            current: None,
            shuffled: false,
        }
    }

    pub fn play_order(&self) -> &[usize] {
        &self.order
    }

    pub fn first(&self) -> Option<usize> {
        self.order.first().copied()
    }

    pub fn next(&self, wrap: bool) -> Option<usize> {
        match self.cursor() {
            Some(cursor) => {
                self.order.get(cursor + 1).copied().or_else(
                    || {
                        if wrap {
                            self.first()
                        } else {
                            None
                        }
                    },
                )
            }
            None => self.first(),
        }
    }

    pub fn prev(&self, wrap: bool) -> Option<usize> {
        match self.cursor() {
            Some(cursor) if cursor > 0 => self.order.get(cursor - 1).copied(),
            _ if wrap => self.order.last().copied(),
            _ if self.current.is_none() => self.first(),
            _ => None,
        }
    }

    pub fn set_shuffle(&mut self, seed: Option<u64>) {
        self.shuffled = seed.is_some();
        self.order = (0..self.tracks.len()).collect();
        if let Some(mut state) = seed {
            // Deterministic Fisher-Yates using a wrapping LCG using its upper bits.
            for tail in (1..self.order.len()).rev() {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                let swap = ((state >> 32) % (tail as u64 + 1)) as usize;
                self.order.swap(tail, swap);
            }
            if let Some(cursor) = self.cursor() {
                self.order.swap(cursor, 0);
            }
        }
    }

    fn cursor(&self) -> Option<usize> {
        let current = self.current?;
        self.order.iter().position(|index| *index == current)
    }
}
