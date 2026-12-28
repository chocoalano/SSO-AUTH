// One fixed zone, so the server and the browser render the same text.
const zone = 'Asia/Jakarta';

const formats = {
    date: new Intl.DateTimeFormat('id-ID', { timeZone: zone, day: 'numeric', month: 'short', year: 'numeric' }),
    day: new Intl.DateTimeFormat('id-ID', {
        timeZone: zone,
        weekday: 'long',
        day: 'numeric',
        month: 'long',
        year: 'numeric',
    }),
    time: new Intl.DateTimeFormat('id-ID', { timeZone: zone, hour: '2-digit', minute: '2-digit' }),
};

export const shortDate = (value: string) => formats.date.format(new Date(value));
export const longDay = (value: string) => formats.day.format(new Date(value));
export const clock = (value: string) => `${formats.time.format(new Date(value))} WIB`;

const short = new Intl.DateTimeFormat('id-ID', { timeZone: zone, day: 'numeric', month: 'short' });
// en-CA writes dates as YYYY-MM-DD, which makes a stable key for a day.
const key = new Intl.DateTimeFormat('en-CA', { timeZone: zone, year: 'numeric', month: '2-digit', day: '2-digit' });

/** The days ending at `until`, oldest first, each with how many of `moments` fell on it. */
export function perDay(until: string, moments: string[], days = 14) {
    const counts = new Map<string, number>();
    for (const moment of moments) {
        const day = key.format(new Date(moment));
        counts.set(day, (counts.get(day) ?? 0) + 1);
    }

    return Array.from({ length: days }, (_, index) => {
        const at = new Date(Date.parse(until) - (days - 1 - index) * 86_400_000);

        return { day: short.format(at), count: counts.get(key.format(at)) ?? 0 };
    });
}
