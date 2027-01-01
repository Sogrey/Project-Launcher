<script setup lang="ts">
/** go tool section for Go projects (mod download = install). */

defineProps<{
  installRunning: boolean
}>()

const emit = defineEmits<{
  (e: 'install'): void
}>()
</script>

<template>
  <p class="section-hint">
    Go 项目 · go；任务见下方列表（go run . 直接运行、build / test 为编译类会限流排队）；未检测到 go 时会提示安装
  </p>
  <button
    class="install-btn"
    :class="{ running: installRunning }"
    title="下载 go.mod 依赖到本地缓存（go mod download）"
    @click="emit('install')"
  >
    {{ installRunning ? '停止下载' : 'go mod download · 拉取依赖' }}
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
  background: rgba(0, 173, 216, 0.18);
  color: #22c3e6;
  border: 1px solid rgba(0, 173, 216, 0.4);
  border-radius: 6px;
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
  font-family: inherit;
}

.install-btn:hover {
  background: rgba(0, 173, 216, 0.28);
}

.install-btn.running {
  background: rgba(251, 113, 133, 0.18);
  color: #fb7185;
  border-color: rgba(251, 113, 133, 0.4);
}
</style>
