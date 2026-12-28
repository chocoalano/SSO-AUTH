export default defineEventHandler(async (event) => {
    const { months } = await readBody(event);

    return useSsoBilling(event).createInvoice(getRouterParam(event, 'tenant')!, months);
});
