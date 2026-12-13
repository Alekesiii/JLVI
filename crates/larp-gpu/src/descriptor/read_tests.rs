// (JLVI 0.5) The reader of a record that a write is under way on, against vodka 0.6.2's
// parking (`wait_for_writer`), which replaces JLVI's port of larpcity 6ee60623 and a9d77b86
// (2048 turns, then 1 ms sleeps). The test keeps its name: a reader that meets a write under
// way waits for it to be published and never keeps a record half written, whatever the timing.
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[test]
fn contended_reader_retries_until_the_record_is_published() {
    #[repr(align(32))]
    struct Slot([u32; 8]);
    let mut slot = Slot([0; 8]);
    let record = &raw mut slot.0;
    let handle = record as u64;
    let first = [1; 8];
    let last = [2; 8];

    // 1. A write under way: the reader parks on the stripe and does not return while it lasts.
    let writer = super::writing(handle);
    // SAFETY: the slot outlives the reader, which has not started yet. Half a record.
    unsafe { (*record)[0] = first[0] };
    std::thread::scope(|scope| {
        let reader = scope.spawn(move || super::read_record::<8>(handle));
        let word = super::stripe(handle);
        let until = Instant::now() + Duration::from_secs(10);
        while word.load(Ordering::Acquire) & super::STRIPE_PARKED == 0 && Instant::now() < until {
            std::thread::yield_now();
        }
        assert!(word.load(Ordering::Acquire) & super::STRIPE_PARKED != 0, "the reader did not park");
        assert!(!reader.is_finished(), "a reader returned while a write was under way");
        // SAFETY: the reader keeps no word of a record read while the write is under way.
        unsafe { record.write(first) };
        // The last writer of the stripe wakes the parked reader.
        drop(writer);
        assert_eq!(reader.join().unwrap(), first);
    });

    // 2. Writes that start and end while readers read: each read is one whole record.
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let readers: Vec<_> = (0..3)
            .map(|_| {
                scope.spawn(|| {
                    let mut reads = 0u32;
                    while !done.load(Ordering::Acquire) || reads == 0 {
                        let got = super::read_record::<8>(handle);
                        assert!(got == first || got == last, "a read mixed two records: {got:?}");
                        reads += 1;
                    }
                    reads
                })
            })
            .collect();
        for n in 0..20_000u32 {
            let words = if n % 2 == 0 { last } else { first };
            let writing = super::writing(handle);
            for (i, w) in words.iter().enumerate() {
                // SAFETY: the slot outlives the scope; one word at a time, as a title write may.
                unsafe { std::ptr::write_volatile(record.cast::<u32>().add(i), *w) };
            }
            drop(writing);
        }
        done.store(true, Ordering::Release);
        for reader in readers {
            assert!(reader.join().unwrap() > 0);
        }
    });
    // The last write (n = 19_999) was `first`.
    // SAFETY: no thread reads or writes the slot any more.
    assert_eq!(unsafe { record.read() }, first);
}
