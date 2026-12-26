pub fn gnu_stable_sort<T: Clone>(v: &mut [T], less: impl Fn(&T, &T) -> bool) {
    if v.is_empty() {
        return;
    }

    let middle = v.len().div_ceil(2);
    merge_sort_with_buffer(&mut v[..middle], &less);
    merge_sort_with_buffer(&mut v[middle..], &less);
    merge_adaptive(v, middle, &less);
}

fn merge_sort_with_buffer<T: Clone>(v: &mut [T], less: &impl Fn(&T, &T) -> bool) {
    let mut step = 7;
    let mut first = 0;
    while v.len() - first >= step {
        insertion_sort(&mut v[first..first + step], less);
        first += step;
    }

    insertion_sort(&mut v[first..], less);
    let mut buffer = v.to_vec();
    while step < v.len() {
        merge_sort_loop(v, &mut buffer, step, less);
        step *= 2;
        merge_sort_loop(&buffer, v, step, less);
        step *= 2;
    }
}

fn insertion_sort<T: Clone>(v: &mut [T], less: &impl Fn(&T, &T) -> bool) {
    for i in 1..v.len() {
        let value = v[i].clone();
        match less(&value, &v[0]) {
            true => {
                v[..=i].rotate_right(1);
            }
            false => {
                let mut last = i;
                while less(&value, &v[last - 1]) {
                    v[last] = v[last - 1].clone();
                    last -= 1;
                }

                v[last] = value;
            }
        }
    }
}

fn merge_sort_loop<T: Clone>(from: &[T], to: &mut [T], step: usize, less: &impl Fn(&T, &T) -> bool) {
    let mut first = 0;
    let mut out = 0;
    while from.len() - first >= 2 * step {
        out = move_merge(&from[first..first + step], &from[first + step..first + 2 * step], to, out, less);
        first += 2 * step;
    }

    let step = step.min(from.len() - first);
    move_merge(&from[first..first + step], &from[first + step..], to, out, less);
}

fn move_merge<T: Clone>(a: &[T], b: &[T], to: &mut [T], mut out: usize, less: &impl Fn(&T, &T) -> bool) -> usize {
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        match less(&b[j], &a[i]) {
            true => {
                to[out] = b[j].clone();
                j += 1;
            }
            false => {
                to[out] = a[i].clone();
                i += 1;
            }
        }

        out += 1;
    }

    for value in a[i..].iter().chain(&b[j..]) {
        to[out] = value.clone();
        out += 1;
    }

    out
}

fn merge_adaptive<T: Clone>(v: &mut [T], middle: usize, less: &impl Fn(&T, &T) -> bool) {
    let len = v.len();
    if middle <= len - middle {
        let buffer = v[..middle].to_vec();
        let (mut i, mut j, mut out) = (0, middle, 0);
        while i < buffer.len() && j < len {
            match less(&v[j], &buffer[i]) {
                true => {
                    v[out] = v[j].clone();
                    j += 1;
                }
                false => {
                    v[out] = buffer[i].clone();
                    i += 1;
                }
            }

            out += 1;
        }

        for value in &buffer[i..] {
            v[out] = value.clone();
            out += 1;
        }

        return;
    }

    let buffer = v[middle..].to_vec();
    if buffer.is_empty() {
        return;
    }

    let (mut a, mut b, mut out) = (middle - 1, buffer.len() - 1, len);
    loop {
        out -= 1;
        match less(&buffer[b], &v[a]) {
            true => {
                v[out] = v[a].clone();
                if a == 0 {
                    for value in buffer[..=b].iter().rev() {
                        out -= 1;
                        v[out] = value.clone();
                    }

                    return;
                }

                a -= 1;
            }
            false => {
                v[out] = buffer[b].clone();
                if b == 0 {
                    return;
                }

                b -= 1;
            }
        }
    }
}
