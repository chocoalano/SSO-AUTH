export default defineEventHandler(async (event) => {
    const { tenant, number } = getRouterParams(event);

    return useSsoBilling(event).check(tenant!, number!);
});
