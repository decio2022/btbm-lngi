import { computed, onUnmounted, ref, shallowRef, watch } from 'vue';
import { START_MS } from '../core/wasm';
import { type Lang, translate } from '../core/i18n';

/**
 * How far before the start the view may be pushed.
 *
 * Nothing changes back there — the walk is pinned to the empty matrix — but the
 * region has to be reachable, otherwise setting the time back stops dead at the
 * first moment of the timeline. A hundred millennia is far enough for any date a
 * `Date` can hold, and keeps the year reel's range in the thousands.
 */
export const PRE_START_MS = 100_000 * 365 * 86_400_000;

/** The fastest the clock runs, in either direction. */
export const SPEED_MAX = 1e8;

const STORAGE_KEY = 'btbm_lngi_clock_v1';

/**
 * Where the clock was when the page last had a say, kept in `localStorage` so
 * a reload — or closing the page and coming back — picks up from there.
 *
 * The position is stored as the distance from the live moment rather than as
 * a moment of its own: "on live" is then exactly `0`, and at 1× the number
 * does not change from one second to the next.
 */
interface ClockState {
    speed: number;
    /** Stopped, with `speed` kept for when it runs again. */
    paused: boolean;
    /** Signed distance from the live position at `savedAt`. */
    offsetMs: number;
    /** Wall-clock time of the reading, to account for the time since. */
    savedAt: number;
}

/**
 * What is stored: the set time, and whether the view is showing it. In live
 * mode the set time is not on screen, but it is still the thing worth keeping
 * — the live moment needs no remembering.
 */
interface SavedClock extends ClockState {
    live: boolean;
}

function loadClock(): SavedClock | null {
    try {
        const raw = localStorage.getItem(STORAGE_KEY);
        if (!raw) return null;
        const data = JSON.parse(raw) as Partial<SavedClock> | null;
        const { speed, offsetMs, savedAt, live, paused } = data ?? {};
        // JSON turns anything non-finite into `null`; a state that does not
        // read back whole is not worth guessing at.
        if (
            typeof speed !== 'number' ||
            typeof offsetMs !== 'number' ||
            typeof savedAt !== 'number' ||
            !Number.isFinite(speed) ||
            !Number.isFinite(offsetMs) ||
            !Number.isFinite(savedAt)
        ) {
            return null;
        }
        // A record without the flag is a set time and nothing else. If that
        // set time is simply now, it reads as live mode; otherwise it is a
        // time somebody set and expects to find again.
        return {
            speed,
            // Records from before there was a pause have no such field.
            paused: paused === true,
            offsetMs,
            savedAt,
            live: typeof live === 'boolean' ? live : offsetMs === 0 && speed === 1,
        };
    } catch {
        return null;
    }
}

function saveClock(data: SavedClock) {
    try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(data));
    } catch {
        /* ignore quota errors and disabled storage */
    }
}

/** How often a clock that is not at 1× writes its position down, in ms. */
const SAVE_INTERVAL = 1000;

/**
 * A clock synchronized with the wall clock.
 *
 * - At 1× the position is re-derived every frame from `Date.now()`, so a page
 *   that sat in the background — or a machine that slept — catches up on the
 *   first frame instead of staying behind for good. `performance.now()` is
 *   allowed to stop while the system is asleep, and integrating it frame by
 *   frame would bake that loss in;
 * - at any other speed it integrates `dt * timeSpeed` instead, because
 *   `Date.now()` only ticks in whole milliseconds and at 10⁸× one of those is
 *   more than a day of walking;
 * - externally, `elapsedMs = virtualElapsed + timeOffsetMs`.
 *
 * `driftMs` accumulates `dt * (timeSpeed - 1)`, so the distance from the live
 * position is `timeOffsetMs + driftMs`: accelerating the clock moves the view
 * forward exactly as a positive offset would, and is reported as such.
 *
 * The view may sit on either side of the live position: the time is simply
 * set, to a moment that has passed or to one that has not come yet.
 *
 * With `stopAtLive`, a clock running fast from the past stops when it catches
 * up: it settles on the live position at 1× instead of sailing on into the
 * future. Only catching up does that — a view already at or past live keeps
 * whatever speed it is given.
 *
 * With `persist`, the set time and the speed outlive the page. The clock is
 * taken to have kept running at its speed while nobody was looking — which is
 * what it already does in a background tab, where the first frame back
 * integrates the whole gap: at 1× a view set a year ahead is still a year
 * ahead, a frozen one is still on the same moment, and a fast one has moved
 * on by as much as it would have with the page open.
 *
 * Live mode shows the live moment at 1× and puts the set time aside rather
 * than throwing it away: leaving live mode brings it back, carried forward
 * the same way. Setting anything while in live mode — a date, a speed, a
 * pause — leaves it of its own accord, starting from the live moment.
 *
 * `paused` stops the clock without touching `timeSpeed`: the walk stands
 * still exactly as it does at 0×, and resuming picks the speed up again.
 */
export function useClock(options: { stopAtLive?: boolean; persist?: boolean } = {}) {
    const stopAtLive = options.stopAtLive ?? false;
    const persist = options.persist ?? false;
    const virtualElapsed = ref(Date.now() - START_MS);
    const timeSpeed = ref(1);
    /** Stopped: the clock runs at 0× whatever `timeSpeed` says. */
    const paused = ref(false);
    /** The speed the clock is actually running at. */
    const rate = () => (paused.value ? 0 : timeSpeed.value);
    const timeOffsetMs = ref(0);
    /**
     * How far virtual time has run ahead of the wall clock. Running the clock
     * fast is the same thing as being handed a growing offset, so it is counted
     * as one: a view pushed forward by acceleration is not "live".
     */
    const driftMs = ref(0);

    /**
     * Whether the view is following the live moment instead of the set time.
     * A first visit starts here: nothing has been set yet.
     */
    const liveMode = ref(true);
    /** The set time, put aside while live mode is on; `null` outside it. */
    const held = shallowRef<ClockState | null>({
        speed: 1,
        paused: false,
        offsetMs: 0,
        savedAt: Date.now(),
    });

    /**
     * Bring a reading of the clock forward to now.
     *
     * The time since is one long step of the integration in `tick`: the clock
     * is taken to have run at its speed the whole while — or to have stood
     * still, if it was paused. A wall clock that was set back in the meantime
     * counts as no time at all.
     */
    function carry(state: ClockState): { speed: number; paused: boolean; offsetMs: number } {
        const now = Date.now();
        const since = Math.max(0, now - state.savedAt);
        let speed = Math.sign(state.speed) * Math.min(SPEED_MAX, Math.abs(state.speed));
        const running = state.paused ? 0 : speed;
        let offset = state.offsetMs + since * (running - 1);
        if (stopAtLive && running > 1 && state.offsetMs < 0 && offset >= 0) {
            // It caught up with live in the meantime, and stopped there.
            speed = 1;
            offset = 0;
        }
        const earliest = -(Math.max(0, now - START_MS) + PRE_START_MS);
        return { speed, paused: state.paused, offsetMs: Math.max(offset, earliest) };
    }

    const saved = persist ? loadClock() : null;
    if (saved) {
        liveMode.value = saved.live;
        if (saved.live) {
            held.value = {
                speed: saved.speed,
                paused: saved.paused,
                offsetMs: saved.offsetMs,
                savedAt: saved.savedAt,
            };
        } else {
            held.value = null;
            const now = carry(saved);
            timeSpeed.value = now.speed;
            paused.value = now.paused;
            timeOffsetMs.value = now.offsetMs;
        }
    }

    // With the offset, so the very first render already shows the set time.
    const elapsedMs = ref(virtualElapsed.value + timeOffsetMs.value);
    const tps = ref(0);

    let raf = 0;
    let last = performance.now();
    let frames = 0;
    let acc = 0;
    let sinceSave = 0;

    /** The clock as it stands. On live the distance is stored as exactly `0`. */
    function reading(): ClockState {
        const offset = timeOffsetMs.value + driftMs.value;
        return {
            speed: timeSpeed.value,
            paused: paused.value,
            offsetMs: Math.abs(offset) < 1 ? 0 : offset,
            savedAt: Date.now(),
        };
    }

    /** Write the set time down — the one put aside, if live mode is on. */
    function save() {
        if (!persist) return;
        saveClock({ live: liveMode.value, ...((liveMode.value && held.value) || reading()) });
    }

    const tick = (now: number) => {
        const dt = now - last;
        last = now;
        const speed = rate();
        if (speed === 1) {
            // Normal speed: the wall clock is the source of truth, so nothing
            // is accumulated and a gap (background tab, sleep) closes at once.
            virtualElapsed.value = Date.now() - START_MS + driftMs.value;
        } else {
            const before = timeOffsetMs.value + driftMs.value;
            virtualElapsed.value += dt * speed;
            driftMs.value += dt * (speed - 1);
            // Checked on the integration step itself, so that only the clock
            // running into live counts — a typed jump across it does not.
            if (stopAtLive && speed > 1 && before < 0 && timeOffsetMs.value + driftMs.value >= 0) {
                timeSpeed.value = 1;
                timeOffsetMs.value = -driftMs.value;
            }
        }
        elapsedMs.value = virtualElapsed.value + timeOffsetMs.value;

        frames += 1;
        acc += dt;
        if (acc >= 500) {
            tps.value = (frames * 1000) / acc;
            frames = 0;
            acc = 0;
        }

        // At 1× the distance from live stands still, and the watcher below has
        // already stored it. At any other speed it moves with every frame;
        // once a second is close enough, since what is stored is carried
        // forward at the same speed when it is read back.
        sinceSave += dt;
        if (speed !== 1 && sinceSave >= SAVE_INTERVAL) {
            sinceSave = 0;
            save();
        }
        raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    onUnmounted(() => cancelAnimationFrame(raf));

    // Every deliberate change — a typed date, a dragged reel, a new speed, a
    // pause, a reset — lands in one of these.
    watch([timeSpeed, timeOffsetMs, liveMode, paused], () => {
        // Live mode is the live moment at 1×. A clock that has been moved off
        // that is a set time again, and the one put aside gives way to it.
        const onLive = rate() === 1 && Math.abs(timeOffsetMs.value + driftMs.value) < 1;
        if (liveMode.value && !onLive) {
            liveMode.value = false;
            held.value = null;
        }
        save();
    });

    if (persist) {
        // What was read back has been carried forward to now — and possibly
        // clamped, or stopped on live — so the stored copy is brought up to
        // date before anything else can go wrong.
        if (saved) save();

        // And once more on the way out, so a reload resumes from the frame it
        // left on. `pagehide` is the one that fires on mobile and when the
        // page goes into the back/forward cache; hiding the tab is covered
        // too, because a hidden tab may be discarded without another word.
        const onHide = () => {
            if (document.visibilityState === 'hidden') save();
        };
        window.addEventListener('pagehide', save);
        document.addEventListener('visibilitychange', onHide);
        onUnmounted(() => {
            window.removeEventListener('pagehide', save);
            document.removeEventListener('visibilitychange', onHide);
        });
    }

    /** The live position, in ms since the start. */
    const liveMs = computed(() => Math.max(0, virtualElapsed.value - driftMs.value));

    /**
     * How far the view can be pushed back: everything up to now, plus the run-up
     * before the start.
     */
    const maxRewindMs = computed(() => liveMs.value + PRE_START_MS);

    /** Signed distance from the live position: negative behind, positive ahead. */
    const offsetMs = computed(() => timeOffsetMs.value + driftMs.value);

    /** How far into the past the view currently sits (`0` = not behind). */
    const rewindMs = computed(() => Math.max(0, -offsetMs.value));

    /** How far into the future the view currently sits (`0` = not ahead). */
    const aheadMs = computed(() => Math.max(0, offsetMs.value));

    /** Whether the view sits exactly on the live position. */
    const atLive = computed(() => Math.abs(offsetMs.value) < 1);

    /**
     * Put the view `ms` away from the live position: negative is the past,
     * positive the future. The past ends at the run-up before the start; the
     * future has no end.
     */
    function setOffset(ms: number) {
        timeOffsetMs.value = Math.max(ms, -maxRewindMs.value) - driftMs.value;
    }

    /** Snap back to the live position, cancelling both the set time and the drift. */
    function goLive() {
        timeOffsetMs.value = -driftMs.value;
    }

    /**
     * Set the time: put the view at `ms` since the start, whichever side of
     * the live position that is. The clock keeps running from there.
     */
    function seek(ms: number) {
        timeOffsetMs.value = Math.max(ms, -PRE_START_MS) - virtualElapsed.value;
    }

    /**
     * Enter or leave live mode.
     *
     * Entering puts the set time aside and shows the live moment at 1×.
     * Leaving brings the set time back, as far along as it has got since.
     */
    function setLiveMode(on: boolean) {
        if (on === liveMode.value) return;
        if (on) {
            held.value = reading();
            timeSpeed.value = 1;
            paused.value = false;
            goLive();
            liveMode.value = true;
        } else {
            const mine = held.value && carry(held.value);
            held.value = null;
            liveMode.value = false;
            if (mine) {
                timeSpeed.value = mine.speed;
                paused.value = mine.paused;
                setOffset(mine.offsetMs);
            }
        }
    }

    /**
     * The set time waiting behind live mode, carried forward to now: its
     * moment (ms since the start), its speed, and whether it is paused. `null`
     * outside live mode, and when the set time is nothing but the live moment
     * itself.
     */
    const heldTime = computed(() => {
        if (!liveMode.value || !held.value) return null;
        const mine = carry(held.value);
        if (mine.speed === 1 && !mine.paused && Math.abs(mine.offsetMs) < 1) return null;
        // Reading `liveMs` is also what makes this follow the clock.
        return { elapsedMs: liveMs.value + mine.offsetMs, speed: mine.speed, paused: mine.paused };
    });

    function reset() {
        virtualElapsed.value = Date.now() - START_MS;
        timeOffsetMs.value = 0;
        driftMs.value = 0;
        timeSpeed.value = 1;
        paused.value = false;
        liveMode.value = true;
        held.value = reading();
    }

    return {
        elapsedMs,
        tps,
        timeSpeed,
        paused,
        timeOffsetMs,
        liveMs,
        maxRewindMs,
        offsetMs,
        rewindMs,
        aheadMs,
        atLive,
        liveMode,
        heldTime,
        setLiveMode,
        setOffset,
        goLive,
        seek,
        reset,
    };
}

/**
 * Absolute time for display, down to the second.
 *
 * `Date` only covers about ±275,000 years, and the later milestones are far
 * past that — asking it for a date there yields `Invalid Date`, so out-of-range
 * moments are described as a distance from the start instead.
 */
export function formatMoment(ms: number, lang: Lang = 'en'): string {
    if (!Number.isFinite(ms)) return translate(lang, 'never');
    if (Math.abs(ms) > 8.64e15) return `${formatDuration(ms, lang)} ${translate(lang, 'after start')}`;
    const date = new Date(ms);
    if (Number.isNaN(date.getTime())) {
        return `${formatDuration(ms, lang)} ${translate(lang, 'after start')}`;
    }
    return date.toLocaleString(lang === 'zh' ? 'zh-CN' : 'en-US', {
        year: 'numeric',
        month: 'short',
        day: 'numeric',
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
        // 24-hour clock in both languages: AM/PM only widens the cell.
        hourCycle: 'h23',
    });
}

/**
 * Below this a countdown's seconds are written in scientific notation.
 *
 * Two decimals of a second round anything under ten milliseconds to `0.00`,
 * which reads as "already there" rather than "nearly there"; `3.21e-3 seconds`
 * keeps the remaining distance visible.
 */
const SMALL_MS = 10;

/** Format milliseconds as `1 year 2 days 3 hours ...` (Chinese has no plurals). */
export function formatDuration(ms: number, lang: Lang = 'en'): string {
    if (ms <= 0) return translate(lang, '0 seconds');
    if (ms < SMALL_MS) {
        const s = (ms / 1000).toExponential(2);
        return lang === 'zh' ? `${s} 秒` : `${s} seconds`;
    }
    let s = ms / 1000;
    const years = Math.floor(s / (86400 * 365));
    s %= 86400 * 365;
    const days = Math.floor(s / 86400);
    s %= 86400;
    const hours = Math.floor(s / 3600);
    s %= 3600;
    const minutes = Math.floor(s / 60);
    s %= 60;
    const parts: string[] = [];
    // English takes the singular and adds `s`; Chinese looks the plural up.
    const push = (v: number, singular: string, zhKey: string) => {
        if (v <= 0) return;
        parts.push(
            lang === 'zh' ? `${v} ${translate(lang, zhKey)}` : `${v} ${singular}${v > 1 ? 's' : ''}`,
        );
    };
    push(years, 'year', 'years');
    push(days, 'day', 'days');
    push(hours, 'hour', 'hours');
    push(minutes, 'minute', 'minutes');
    if (s > 0) {
        parts.push(
            lang === 'zh' ? `${s.toFixed(2)} ${translate(lang, 'seconds')}` : `${s.toFixed(2)} seconds`,
        );
    }
    return parts.length ? parts.join(' ') : translate(lang, '0 seconds');
}

/**
 * Duration with abbreviated units (`2d 2h 14min 52s`), for rows where the full
 * spelling would wrap. Every non-zero unit is kept — the abbreviations are what
 * makes it fit, not dropping precision.
 */
export function formatDurationShort(ms: number, lang: Lang = 'en'): string {
    if (ms <= 0) return lang === 'zh' ? '0秒' : '0s';
    // A level can end inside the same second the walk is in, so the sub-second
    // range keeps a reading instead of going blank. Up to ten seconds the
    // tenths matter — that is the scale a level bar actually moves at.
    if (ms < SMALL_MS) {
        const s = (ms / 1000).toExponential(2);
        return lang === 'zh' ? `${s}秒` : `${s}s`;
    }
    if (ms < 1000) {
        const hundredths = (Math.floor(ms / 10) / 100).toFixed(2);
        return lang === 'zh' ? `${hundredths}秒` : `${hundredths}s`;
    }
    if (ms < 10_000) {
        const tenths = (Math.floor(ms / 100) / 10).toFixed(1);
        return lang === 'zh' ? `${tenths}秒` : `${tenths}s`;
    }
    let s = Math.floor(ms / 1000);
    const spans: [number, string, string][] = [];
    const units: [number, string, string][] = [
        [31_536_000, 'y', '年'],
        [86_400, 'd', '天'],
        [3_600, 'h', '小时'],
        [60, 'min', '分'],
        [1, 's', '秒'],
    ];
    for (const [size, en, zh] of units) {
        const v = Math.floor(s / size);
        s -= v * size;
        // Once the span runs into years, seconds are noise.
        if (size === 1 && spans.length > 0 && spans[0][1] === 'y') continue;
        if (v > 0) spans.push([v, en, zh]);
    }
    return spans
        .map(([v, en, zh]) => (lang === 'zh' ? `${v}${zh}` : `${v}${en}`))
        .join(lang === 'zh' ? '' : ' ');
}
