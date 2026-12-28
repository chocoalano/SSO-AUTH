export default defineEventHandler(async (event) => {
    const sso = await requireSso(event);

    return {
        sub: sso.sub,
        userId: sso.userId,
        tenants: sso.tenants.map((tenant) => tenant.id),
        member: sso.isMember('toko-sari'),
    };
});
