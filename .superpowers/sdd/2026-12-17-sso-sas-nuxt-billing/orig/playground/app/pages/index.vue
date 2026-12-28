<script setup lang="ts">
const { loggedIn, user, error, login, logout } = useSso();
</script>

<template>
    <main>
        <p v-if="error" id="error">{{ error }}</p>
        <template v-if="loggedIn">
            <p id="name">{{ user?.name }}</p>
            <NuxtLink id="to-protected" to="/protected">Halaman terlindung</NuxtLink>
            <button id="logout" type="button" @click="logout()">Keluar</button>
        </template>
        <button v-else id="login" type="button" @click="login()">Masuk</button>
    </main>
</template>
