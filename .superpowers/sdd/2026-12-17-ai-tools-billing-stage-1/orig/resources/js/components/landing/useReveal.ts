import { useEffect } from 'react';

/** Lets `[data-reveal]` elements rise into place once as they enter the screen. */
export function useReveal() {
    useEffect(() => {
        const observer = new IntersectionObserver(
            (entries) =>
                entries
                    .filter((entry) => entry.isIntersecting)
                    .forEach((entry) => {
                        entry.target.classList.add('is-visible');
                        observer.unobserve(entry.target);
                    }),
            { rootMargin: '0px 0px -10% 0px' },
        );

        document.querySelectorAll('[data-reveal]').forEach((element) => observer.observe(element));
        document.documentElement.classList.add('reveal-ready');

        return () => {
            observer.disconnect();
            document.documentElement.classList.remove('reveal-ready');
        };
    }, []);
}
