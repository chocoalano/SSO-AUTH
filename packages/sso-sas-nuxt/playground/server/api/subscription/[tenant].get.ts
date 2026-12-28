// For the tests only: it checks nobody, as a background job would not.
export default defineEventHandler((event) => getSsoSubscription(getRouterParam(event, 'tenant')!));
