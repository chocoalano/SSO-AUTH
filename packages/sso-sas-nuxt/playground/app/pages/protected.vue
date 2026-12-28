<script setup lang="ts">
definePageMeta({ middleware: 'sso' });

const { user, tenants } = useSso();
</script>

<template>
    <main>
        <p id="protected-name">{{ user?.name }}</p>
        <ul>
            <li v-for="tenant in tenants" :key="tenant.id">{{ tenant.name }}</li>
        </ul>
        <NuxtLink to="/">Beranda</NuxtLink>
    </main>
</template>
