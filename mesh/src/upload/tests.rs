use super::*;

fn demand(rate_mbps: u32, copies: u32) -> Demand {
    Demand {
        rate_mbps,
        copies,
        blind: false,
        voice_peers: 3,
    }
}

#[test]
fn default_half_can_change_or_be_removed_without_refilling_a_rolling_second() {
    let t = Instant::now();
    let mut pool = Pool::new(t);
    assert_eq!(pool.status(t).allowance_kbps, Some(0));
    pool.observe(Some(40_000), t);
    assert_eq!(pool.status(t).ceiling_kbps, Some(20_000));
    assert!(pool.charge(t, 2_500_000));
    assert!(!pool.charge(t, 1));
    pool.set_percent(Some(75), t);
    assert_eq!(pool.status(t).ceiling_kbps, Some(30_000));
    assert!(pool.charge(t, 1_250_000));
    assert!(!pool.charge(t, 1));
    pool.set_percent(None, t);
    assert_eq!(pool.status(t).ceiling_kbps, None);
    assert!(pool.charge(t, 4_000_000));
    pool.set_percent(Some(25), t);
    assert_eq!(pool.status(t).allowance_kbps, Some(10_000));
    assert!(!pool.charge(t + Duration::from_millis(999), 1));
    assert!(pool.charge(t + Duration::from_secs(1), 1_250_000));
    assert_eq!(pool.reserved, 9_000_000);
    for bad in [0, 101, 255] {
        pool.set_percent(Some(bad), t + Duration::from_secs(1));
        assert_eq!(
            pool.status(t + Duration::from_secs(1)).ceiling_kbps,
            Some(20_000)
        );
    }
}

#[test]
fn simultaneous_engines_use_one_atomic_limit_even_during_reopens() {
    let control = Control::default();
    control.observe(Some(40_000));
    let a = control.register();
    let b = control.register();
    let d = demand(5, 3);
    assert_eq!(a.update(d), 15);
    assert_eq!(b.update(d), 10);
    assert_eq!(a.update(d), 10);
    let gate = std::sync::Barrier::new(2);
    std::thread::scope(|s| {
        for session in [&a, &b] {
            s.spawn(|| {
                gate.wait();
                for _ in 0..500 {
                    session.charge(5_000);
                }
            });
        }
    });
    assert_eq!(control.forwarded_bytes(), 2_500_000);
    drop(a);
    assert_eq!(b.update(d), 15);
    let c = control.register();
    assert_eq!(c.update(demand(5, 1)), 5);
    assert!(!c.charge(1));
}

#[test]
fn stable_whole_copies_respect_manual_capacity_and_blind_minimum() {
    let control = Control::default();
    control.observe(Some(40_000));
    let a = control.register();
    let b = control.register();
    let c = control.register();
    let blind = Demand {
        blind: true,
        ..demand(8, 3)
    };
    a.update(demand(5, 1));
    assert_eq!(b.update(blind), 0);
    assert_eq!(c.update(demand(5, 3)), 15);
    control.set_percent(Some(75));
    assert_eq!(a.update(demand(5, 1)), 5);
    assert_eq!(b.update(blind), 16);
    assert_eq!(c.update(demand(5, 3)), 5);
    assert_eq!(b.update(Demand { copies: 1, ..blind }), 0);
    assert_eq!(c.update(demand(5, 3)), 15);
}

#[test]
fn reserves_voice_pauses_on_severe_pressure_and_restarts_in_steps() {
    let t = Instant::now();
    let mut pool = Pool::new(t);
    pool.rooms.insert(0, demand(5, 3));
    pool.observe(Some(40_000), t);
    pool.set_percent(Some(100), t);
    assert_eq!(pool.status(t).allowance_kbps, Some(39_712));
    pool.set_percent(Some(50), t);
    pool.pressure(false, t);
    assert_eq!(pool.status(t).allowance_kbps, Some(7_500));
    assert_eq!(pool.offer(0), 5);
    pool.pressure(true, t);
    assert!(!pool.charge(t, 1));
    assert_eq!(pool.offer(0), 0);
    let mut series = Vec::new();
    for i in 1..=22 {
        let now = t + Duration::from_secs(i);
        pool.observe(Some(40_000), now);
        series.push(pool.status(now).allowance_kbps.unwrap());
    }
    assert_eq!(&series[..5], &[0, 0, 2_000, 2_000, 4_000]);
    assert!(
        series
            .windows(2)
            .all(|pair| pair[0] <= pair[1] && pair[1] - pair[0] <= 2_000)
    );
    assert_eq!(series[21], 20_000);
    assert_eq!(pool.offer(0), 15);
}

#[test]
fn ordinary_counter_noise_does_not_start_a_recovery() {
    let t = Instant::now();
    let mut pool = Pool::new(t);
    for (i, rate) in [40_000, 39_800, 39_900, 40_000, 39_998]
        .into_iter()
        .enumerate()
    {
        let now = t + Duration::from_secs(i as u64);
        pool.observe(Some(rate), now);
        assert_eq!(pool.status(now).allowance_kbps, Some(rate / 2));
        assert!(!pool.status(now).recovering);
    }
}

#[test]
fn an_old_or_lost_estimate_cannot_keep_an_earlier_allowance() {
    let t = Instant::now();
    let mut pool = Pool::new(t);
    pool.observe(Some(40_000), t);
    assert!(!pool.charge(t + STALE, 1));
    let now = t + STALE;
    assert_eq!(pool.status(now).available_kbps, None);
    pool.observe(Some(40_000), now);
    assert!(pool.status(now).recovering);
    pool.observe(None, now);
    assert_eq!(pool.status(now).allowance_kbps, Some(0));
}

#[test]
fn opt_out_of_speed_limit_still_protects_voice_and_stops_when_capacity_vanishes() {
    let t = Instant::now();
    let mut pool = Pool::new(t);
    pool.rooms.insert(0, demand(18, 3));
    pool.set_percent(None, t);
    assert_eq!(pool.offer(0), 54);
    pool.observe(Some(40_000), t);
    assert!(pool.charge(t, 6_000_000));
    pool.pressure(true, t);
    pool.set_percent(Some(90), t);
    pool.set_percent(None, t);
    assert!(!pool.charge(t, 1));
    pool.observe(Some(1_000), t);
    assert_eq!(pool.offer(0), 0);
    pool.observe(Some(0), t);
    assert_eq!(pool.status(t).allowance_kbps, Some(0));
}

#[test]
fn tight_rolling_limit_also_holds_across_bin_boundaries() {
    let mut window = Window::default();
    let t = Instant::now();
    for i in 0..1000 {
        assert!(window.charge(t + Duration::from_millis(i), 8, 1));
    }
    assert!(window.entries.len() <= 201);
    assert!(!window.charge(t + Duration::from_millis(1000), 8, 2));
    assert!(window.charge(t + Duration::from_millis(1004), 8, 5));
    assert!(!window.charge(t + Duration::from_millis(1005), 8, 1));
}
