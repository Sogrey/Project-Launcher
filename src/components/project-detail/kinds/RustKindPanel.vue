<script setup lang="ts">
/** Cargo tool section for Rust projects (fixed task set, fetch = install). */

defineProps<{
  installRunning: boolean
}>()

const emit = defineEmits<{
  (e: 'install'): void
}>()
</script>

<template>
  <p class="section-hint">
    Rust 项目 · Cargo；任务（run / check / build / clippy / test 等）见下方列表，build·check 类同样受限流排队
  </p>
  <button
    class="install-btn"
    :class="{ running: installRunning }"
    title="下载依赖，不编译（cargo fetch）"
    @click="emit('install')"
  >
    {{ installRunning ? '停止 fetch' : 'cargo fetch · 下载依赖' }}
  </button>
</template>

<style scoped>
.section-hint {
  font-size: 12px;
  color: rgba(186, 210, 240, 0.45);
  margin: -4px 0 12px;
}

.install-btn {
  width: 100%;
  padding: 10px;
  background: rgba(56, 189, 248, 0.18);
  color: #38bdf8;
  border: 1px solid rgba(56, 189, 248, 0.4);
  border-radius: 6px;
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
  font-family: inherit;
}

.install-btn:hover {
  background: rgba(56, 189, 248, 0.28);
}

.install-btn.running {
  background: rgba(251, 113, 133, 0.18);
  color: #fb7185;
  border-color: rgba(251, 113, 133, 0.4);
}
</style>
