//! Sorts a list the way the C library of the original did. Equal ones do not keep their order there, and which one ends up
//! first decides what the computer does.

/// Up to so many are sorted by looking for the largest again and again.
const SMALL: usize = 8;

/// `order` gives more than 0 when the first of two comes behind the second.
pub fn sort<T>(list: &mut [T], order: impl Fn(&T, &T) -> i32) {
    if list.len() < 2 {
        return;
    }
    let mut waiting = Vec::new();
    let mut part = Some((0, list.len() - 1));
    while let Some((low, high)) = part {
        part = if high - low < SMALL {
            sort_small(&mut list[low..=high], &order);
            None
        } else {
            let (left, right) = divide(list, low, high, &order);
            let lower = (low + 1 < right).then(|| (low, right - 1));
            let upper = (left < high).then_some((left, high));
            // The larger part waits. `left` can lie one behind the end.
            let upper_waits = (right - low) as isize <= high as isize - left as isize;
            let (next, later) = if upper_waits { (lower, upper) } else { (upper, lower) };
            waiting.extend(later);
            next
        }
        .or_else(|| waiting.pop());
    }
}

fn sort_small<T>(list: &mut [T], order: &impl Fn(&T, &T) -> i32) {
    for last in (1..list.len()).rev() {
        let mut largest = 0;
        for i in 1..=last {
            if order(&list[i], &list[largest]) > 0 {
                largest = i;
            }
        }
        list.swap(largest, last);
    }
}

/// Parts a stretch by its middle one: where the larger ones begin, and where that one lies now.
fn divide<T>(list: &mut [T], low: usize, high: usize, order: &impl Fn(&T, &T) -> i32) -> (usize, usize) {
    list.swap(low + (high - low).div_ceil(2), low);
    let (mut left, mut right) = (low, high + 1);
    loop {
        left += 1;
        while left <= high && order(&list[left], &list[low]) <= 0 {
            left += 1;
        }
        right -= 1;
        while right > low && order(&list[right], &list[low]) >= 0 {
            right -= 1;
        }
        if right < left {
            break;
        }
        list.swap(left, right);
    }
    list.swap(low, right);
    (left, right)
}

#[cfg(test)]
mod tests {
    use super::sort;

    #[test]
    fn all_lengths_are_sorted() {
        for length in 0..40 {
            let mut list: Vec<i32> = (0..length).map(|i| i * 7919 % 13).collect();
            let mut right = list.clone();
            right.sort_unstable();
            sort(&mut list, |a, b| a - b);
            assert_eq!(list, right);
        }
    }

    #[test]
    fn equal_ones_change_places() {
        let mut list = [(1, 'a'), (1, 'b'), (1, 'c')];
        sort(&mut list, |a, b| a.0 - b.0);
        // The first is taken for the largest and goes to the end each time.
        assert_eq!(list.map(|(_, name)| name), ['b', 'c', 'a']);
    }
}
