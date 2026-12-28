export default defineEventHandler(async (event) => {
    const sso = await requireSso(event);
    const billing = useSsoBilling(event);
    const tenant = getRouterParam(event, 'tenant')!;
    const subscription = await billing.subscription(tenant);
    const invoices = sso.can(tenant, 'demo.billing') ? await billing.invoices(tenant) : [];

    return { subscription, invoices };
});
