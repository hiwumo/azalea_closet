# Closet Plugin

A simple 1.8.9 [Azalea](https://github.com/azalea-rs/azalea) plugin to help your bot gain an advantage in PvP. This provides several different modules to properly implement advantages and limit anticheat flagging - whether legitimate (closeting) or blatant.

View the [documentation](https://hiwumo.github.io/azalea_closet/azalea_closet/) for information on how to implement each module.

Features:
- [x] Velocity
  - [x] Velocity multipliers
  - [x] Activation ticks
  - [x] Kite mode
- [x] Fakelag
  - [x] Constant delay
  - [x] Dynamic
  - [x] Blink
- [x] Jump reset
- [x] W Tap
- [x] Reach (attack)
- [x] CPS Limiter
- [x] Headhitter
- [ ] Position prediction
- [ ] Hitselect
- [ ] Blockhit
- [ ] Backtrack
- [ ] Static pathfinder (optimise for pvp)

## Usage

> [!IMPORTANT]
> The crate will be continuously updated for the latest Azalea version only.

To start using the plugin, add it to your dependencies in `Cargo.toml`:
```
azalea = { git = "https://github.com/azalea-rs/azalea", branch = "main" }
azalea_closet = { git = "https://github.com/hiwumo/azalea_closet", branch = "main" }
``` 

Add the plugin to your `ClientBuilder` or `SwarmBuilder`:
```rust
ClientBuilder::new()
    .add_plugins(azalea_closet::ClosetPlugin)
```

## Modules

Each module has detailed documentation in its source. See the [documentation](https://hiwumo.github.io/azalea_closet/azalea_closet/) or run `cargo doc` for full API docs.

### Velocity

Scales incoming knockback by configurable horizontal/vertical multipliers. Supports activation tick delays, probability gating, a water check, and kite mode (different multipliers when the attacker is behind you).

### Reach

Gates attacks behind a configurable distance range, preventing the bot from hitting at unrealistic distances. Supports line-of-sight checks, sprint/water conditions, and vertical distance limits.

By default, Azalea does not perform any checks on attacks including reach. This module ensures you safely reach to bypass anticheats.

### Fakelag

A local TCP proxy that sits between the bot and the server. Lets you buffer, delay, or batch packets at runtime. Supports hold/release for on-demand packet buffering, fixed latency injection, and jitter.

### W Tap

Tick-driven sprint cancellation controller which briefly drops sprint after an attack so the next hit applies full sprint knockback. You drive it from your combat loop, not the ECS.

It's recommended to see the example for this module.

### CPS Limiter

Rate-limits outgoing attacks using a token bucket. Periodically resamples a CPS value from a configured range to produce natural fluctuation. Runs as an ECS system that intercepts queued attacks.

This supports burst clicking, jitter clicking, butterfly clicking, or plain fixed interval clicking without dropping hits at critical moments.

### Jump Reset

Predictive jump reset controller. Estimates when an incoming hit is likely and schedules a jump so the bot is airborne on impact, reducing horizontal knockback. You drive it from your combat loop.

It's recommended to see the example for this module.

### Headhitter

Automatic ceiling jump spam. When enabled, the bot detects solid blocks directly above its head and repeatedly jumps with minimal delay, bouncing off the ceiling. This resets vertical velocity faster than a normal jump arc and land crits, letting the bot land and attack sooner. Toggle on/off at runtime via the `HeadhitterExt` trait.
