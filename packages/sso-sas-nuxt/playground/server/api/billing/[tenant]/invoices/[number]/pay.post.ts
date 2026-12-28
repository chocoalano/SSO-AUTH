export default defineEventHandler(async (event) => {
    const { tenant, number } = getRouterParams(event);

    return { url: await useSsoBilling(event).pay(tenant!, number!, '/tagihan') };
});
