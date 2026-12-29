/// 播放模式。单曲循环下 next()/previous() 返回当前曲目；顺序播放在两端停止，列表循环在两端回绕。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayMode {
    Sequential,
    RepeatOne,
    RepeatAll,
    Shuffle,
}

/// 独立的播放队列，不依赖 Slint UI，也不依赖音频引擎。
pub struct PlaybackQueue<T> {
    items: Vec<T>,
    current: Option<usize>,
    mode: PlayMode,
    shuffle_order: Vec<usize>,
    shuffle_pos: usize,
    rng_state: u64,
}

impl<T> PlaybackQueue<T> {
    pub fn new() -> Self {
        Self::with_mode_and_seed(PlayMode::Sequential, 0x9E3779B97F4A7C15)
    }

    pub fn with_mode(mode: PlayMode) -> Self {
        Self::with_mode_and_seed(mode, 0x9E3779B97F4A7C15)
    }

    /// 使用固定随机种子创建队列，便于测试随机播放顺序。
    pub fn with_mode_and_seed(mode: PlayMode, seed: u64) -> Self {
        Self {
            items: Vec::new(),
            current: None,
            mode,
            shuffle_order: Vec::new(),
            shuffle_pos: 0,
            rng_state: if seed == 0 { 1 } else { seed },
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn items(&self) -> &[T] {
        &self.items
    }

    pub fn mode(&self) -> PlayMode {
        self.mode
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    pub fn current(&self) -> Option<&T> {
        self.current.and_then(|i| self.items.get(i))
    }

    pub fn add(&mut self, item: T) -> usize {
        let index = self.items.len();
        self.items.push(item);
        if self.mode == PlayMode::Shuffle {
            self.rebuild_shuffle(true);
        }
        index
    }

    /// 将曲目插入到「下一首播放」位置：当前曲目之后；无当前曲目时插入到队列开头。
    pub fn insert_next(&mut self, item: T) -> usize {
        let index = match self.current {
            Some(cur) if cur < self.items.len() => cur + 1,
            _ => 0,
        };
        self.items.insert(index, item);
        if let Some(cur) = self.current.as_mut()
            && index <= *cur
        {
            *cur += 1;
        }
        if self.mode == PlayMode::Shuffle {
            self.rebuild_shuffle(true);
        }
        index
    }

    /// 把曲目从 `from` 移到 `to`，同步当前索引并保持随机顺序一致。
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        let len = self.items.len();
        if from >= len || to >= len || from == to {
            return false;
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        self.current = self.current.map(|cur| {
            if cur == from {
                to
            } else if from < cur && to >= cur {
                cur - 1
            } else if from > cur && to <= cur {
                cur + 1
            } else {
                cur
            }
        });
        if self.mode == PlayMode::Shuffle {
            self.rebuild_shuffle(true);
        }
        true
    }

    /// 移除指定下标曲目。若移除的是当前曲目，当前指针顺延到下一首（或末尾）。
    pub fn remove(&mut self, index: usize) -> Option<T> {
        if index >= self.items.len() {
            return None;
        }
        let removed = self.items.remove(index);
        self.current = match self.current {
            None => None,
            Some(_) if self.items.is_empty() => None,
            Some(cur) if index < cur => Some(cur - 1),
            Some(cur) if index == cur => Some(cur.min(self.items.len() - 1)),
            Some(cur) => Some(cur),
        };
        if self.mode == PlayMode::Shuffle {
            self.rebuild_shuffle(true);
        }
        Some(removed)
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.current = None;
        self.shuffle_order.clear();
        self.shuffle_pos = 0;
    }

    pub fn set_mode(&mut self, mode: PlayMode) {
        self.mode = mode;
        if mode == PlayMode::Shuffle {
            self.rebuild_shuffle(true);
        }
    }

    pub fn set_current(&mut self, index: usize) -> bool {
        if index >= self.items.len() {
            return false;
        }
        self.current = Some(index);
        if self.mode == PlayMode::Shuffle {
            self.rebuild_shuffle(true);
        }
        true
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<&T> {
        if self.items.is_empty() {
            return None;
        }
        let len = self.items.len();
        let next_index = match self.mode {
            PlayMode::RepeatOne => self.current.unwrap_or(0),
            PlayMode::Sequential => match self.current {
                None => 0,
                Some(cur) if cur + 1 < len => cur + 1,
                Some(_) => return None,
            },
            PlayMode::RepeatAll => match self.current {
                None => 0,
                Some(cur) => (cur + 1) % len,
            },
            PlayMode::Shuffle => {
                if self.shuffle_order.len() != len {
                    self.rebuild_shuffle(true);
                }
                if self.current.is_none() {
                    if self.shuffle_order.is_empty() {
                        self.rebuild_shuffle(false);
                    }
                    self.shuffle_pos = 0;
                } else if self.shuffle_pos + 1 < self.shuffle_order.len() {
                    self.shuffle_pos += 1;
                } else {
                    self.rebuild_shuffle(false);
                    self.shuffle_pos = 0;
                }
                self.shuffle_order[self.shuffle_pos]
            }
        };
        self.current = Some(next_index);
        self.current()
    }

    pub fn previous(&mut self) -> Option<&T> {
        if self.items.is_empty() {
            return None;
        }
        let len = self.items.len();
        let prev_index = match self.mode {
            PlayMode::RepeatOne => self.current.unwrap_or(0),
            PlayMode::Sequential => match self.current {
                Some(cur) if cur > 0 => cur - 1,
                _ => return None,
            },
            PlayMode::RepeatAll => match self.current {
                Some(0) => len - 1,
                Some(cur) => cur - 1,
                None => 0,
            },
            PlayMode::Shuffle => {
                if self.shuffle_order.len() != len {
                    self.rebuild_shuffle(true);
                }
                if self.current.is_none() {
                    self.shuffle_pos = 0;
                } else if self.shuffle_pos > 0 {
                    self.shuffle_pos -= 1;
                } else {
                    self.shuffle_pos = self.shuffle_order.len().saturating_sub(1);
                }
                self.shuffle_order[self.shuffle_pos]
            }
        };
        self.current = Some(prev_index);
        self.current()
    }

    fn next_rand(&mut self) -> u64 {
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// 重建洗牌顺序；`keep_current_first` 为真且当前曲目存在时，将当前曲目固定在首位。
    fn rebuild_shuffle(&mut self, keep_current_first: bool) {
        let len = self.items.len();
        let mut order: Vec<usize> = (0..len).collect();
        if len <= 1 {
            self.shuffle_order = order;
            self.shuffle_pos = 0;
            return;
        }
        for i in (1..len).rev() {
            let j = (self.next_rand() % (i as u64 + 1)) as usize;
            order.swap(i, j);
        }
        if let Some(cur) = self.current {
            if keep_current_first {
                if let Some(pos) = order.iter().position(|&x| x == cur) {
                    order.swap(0, pos);
                }
            } else if order[0] == cur {
                order.swap(0, 1);
            }
        }
        self.shuffle_order = order;
        self.shuffle_pos = 0;
    }
}

impl<T> Default for PlaybackQueue<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "queue_tests.rs"]
mod tests;
