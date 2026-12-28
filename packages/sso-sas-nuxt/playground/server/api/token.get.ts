// Only here so the tests can see that a token is available. Never send one to a browser.
export default defineEventHandler(async (event) => ({ token: await getSsoAccessToken(event) }));
