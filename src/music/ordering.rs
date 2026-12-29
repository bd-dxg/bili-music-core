use std::collections::HashSet;

/// 合并默认顺序与自定义顺序。
/// 规则：不在自定义顺序里的新增项按默认顺序排在最前；其余项按自定义顺序排列；
/// 自定义顺序里已删除或重复的 id 会被忽略。
pub fn ordered_ids(default_ids: &[i64], custom: Option<&[i64]>) -> Vec<i64> {
    let Some(custom) = custom else {
        return default_ids.to_vec();
    };
    let default_set: HashSet<i64> = default_ids.iter().copied().collect();
    let custom_set: HashSet<i64> = custom.iter().copied().collect();
    let mut result = Vec::with_capacity(default_ids.len());
    for &id in default_ids {
        if !custom_set.contains(&id) {
            result.push(id);
        }
    }
    let mut seen = HashSet::new();
    for &id in custom {
        if default_set.contains(&id) && seen.insert(id) {
            result.push(id);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::ordered_ids;

    #[test]
    fn no_custom_order_keeps_default() {
        assert_eq!(ordered_ids(&[3, 2, 1], None), vec![3, 2, 1]);
    }

    #[test]
    fn custom_order_applies_and_ignores_stale_or_duplicate_ids() {
        assert_eq!(
            ordered_ids(&[3, 2, 1], Some(&[1, 3, 1, 99])),
            vec![2, 1, 3]
        );
    }

    #[test]
    fn new_ids_not_in_custom_order_come_first_in_default_order() {
        assert_eq!(
            ordered_ids(&[5, 4, 3, 2, 1], Some(&[1, 2, 3])),
            vec![5, 4, 1, 2, 3]
        );
    }
}
