    use super::*;

    fn q(items: &[&str]) -> PlaybackQueue<String> {
        let mut queue = PlaybackQueue::new();
        for item in items {
            queue.add((*item).to_string());
        }
        queue
    }

    #[test]
    fn insert_next_places_after_current_and_falls_back_to_front() {
        let mut queue = q(&["a", "b"]);
        assert_eq!(queue.insert_next("x".to_string()), 0);
        assert_eq!(queue.items(), ["x", "a", "b"]);
        queue.set_current(1);
        assert_eq!(queue.insert_next("y".to_string()), 2);
        assert_eq!(queue.items(), ["x", "a", "y", "b"]);
        assert_eq!(queue.current_index(), Some(1));
        assert_eq!(queue.current().map(String::as_str), Some("a"));
    }

    #[test]
    fn move_item_reorders_and_tracks_current() {
        let mut queue = q(&["a", "b", "c", "d"]);
        queue.set_current(1);
        assert!(!queue.move_item(1, 1));
        assert!(!queue.move_item(9, 0));
        assert!(queue.move_item(0, 2));
        assert_eq!(queue.items(), ["b", "c", "a", "d"]);
        assert_eq!(queue.current_index(), Some(0));
        assert!(queue.move_item(0, 3));
        assert_eq!(queue.items(), ["c", "a", "d", "b"]);
        assert_eq!(queue.current_index(), Some(3));
        assert!(queue.move_item(0, 1));
        assert_eq!(queue.current_index(), Some(3));
        assert_eq!(queue.current().map(String::as_str), Some("b"));
    }

    #[test]
    fn sequential_add_next_previous_and_remove() {
        let mut queue = q(&["a", "b", "c"]);
        assert_eq!(queue.next().map(String::as_str), Some("a"));
        assert_eq!(queue.next().map(String::as_str), Some("b"));
        assert_eq!(queue.current_index(), Some(1));
        assert_eq!(queue.previous().map(String::as_str), Some("a"));
        assert_eq!(queue.previous().map(String::as_str), None);
        queue.set_current(2);
        assert_eq!(queue.next().map(String::as_str), None);
        assert_eq!(queue.remove(1).as_deref(), Some("b"));
        assert_eq!(queue.items().len(), 2);
        assert_eq!(queue.current().map(String::as_str), Some("c"));
        assert_eq!(queue.remove(99), None);
        queue.clear();
        assert!(queue.is_empty());
        assert_eq!(queue.current(), None);
        assert_eq!(queue.next(), None);
    }

    #[test]
    fn remove_before_current_adjusts_index() {
        let mut queue = q(&["a", "b", "c"]);
        queue.set_current(2);
        assert_eq!(queue.remove(0).as_deref(), Some("a"));
        assert_eq!(queue.current_index(), Some(1));
        assert_eq!(queue.current().map(String::as_str), Some("c"));
    }

    #[test]
    fn repeat_one_stays_on_current() {
        let mut queue = PlaybackQueue::with_mode(PlayMode::RepeatOne);
        queue.add("a");
        queue.add("b");
        assert_eq!(queue.next().copied(), Some("a"));
        assert_eq!(queue.next().copied(), Some("a"));
        assert_eq!(queue.previous().copied(), Some("a"));
        assert_eq!(queue.current_index(), Some(0));
    }

    #[test]
    fn repeat_all_wraps_both_directions() {
        let mut queue = PlaybackQueue::with_mode(PlayMode::RepeatAll);
        queue.add("a");
        queue.add("b");
        assert_eq!(queue.previous().copied(), Some("a"));
        assert_eq!(queue.previous().copied(), Some("b"));
        assert_eq!(queue.next().copied(), Some("a"));
        assert_eq!(queue.next().copied(), Some("b"));
        assert_eq!(queue.next().copied(), Some("a"));
    }

    #[test]
    fn shuffle_visits_all_items_once_before_repeating() {
        let mut queue = PlaybackQueue::with_mode_and_seed(PlayMode::Shuffle, 42);
        for i in 0..8 {
            queue.add(i);
        }
        let mut order = Vec::new();
        for _ in 0..8 {
            order.push(*queue.next().unwrap());
        }
        order.sort_unstable();
        assert_eq!(order, vec![0, 1, 2, 3, 4, 5, 6, 7]);
        // 第一轮结束后继续随机播放，不应立刻重复上一个曲目
        let last = *queue.current().unwrap();
        assert_ne!(*queue.next().unwrap(), last);
    }

    #[test]
    fn shuffle_with_current_keeps_current_first_then_random() {
        let mut queue = PlaybackQueue::with_mode_and_seed(PlayMode::Shuffle, 7);
        for i in 0..6 {
            queue.add(i);
        }
        assert!(queue.set_current(3));
        let mut seen = vec![3];
        for _ in 0..5 {
            let item = *queue.next().unwrap();
            assert_ne!(item, 3, "不应再次播放当前曲目");
            assert!(!seen.contains(&item), "不应重复曲目 {item}");
            seen.push(item);
        }
        seen.sort_unstable();
        assert_eq!(seen, vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn mode_switch_remove_current_and_clear_keep_shuffle_consistent() {
        let mut queue = PlaybackQueue::new();
        queue.add("a");
        queue.add("b");
        queue.add("c");
        queue.set_current(1);
        queue.set_mode(PlayMode::Shuffle);
        assert!(queue.next().is_some());
        let removed = queue.remove(queue.current_index().unwrap()).unwrap();
        assert!(!removed.is_empty());
        assert_eq!(queue.len(), 2);
        assert!(queue.current().is_some());
        queue.clear();
        assert_eq!(queue.next(), None);
        queue.add("x");
        assert_eq!(queue.next().copied(), Some("x"));
    }
