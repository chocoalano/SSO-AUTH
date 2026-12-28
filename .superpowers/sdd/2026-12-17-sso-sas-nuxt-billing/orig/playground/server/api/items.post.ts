export default defineEventHandler(async (event) => {
    await requireSso(event);

    return { ok: true };
});
