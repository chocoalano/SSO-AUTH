const users = new Map<string, string>();

export default defineNitroPlugin(() => {
    defineSsoAccount({
        async sync(identity) {
            users.set(identity.sub, identity.name ?? '');

            return { userId: `u-${identity.sub}` };
        },
        async suspended(sub, value) {
            console.log(`suspended ${sub} ${value}`);
        },
        async deleted(sub) {
            console.log(`deleted ${sub}`);
        },
    });
});
