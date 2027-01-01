<script setup lang="ts">
/** uv tool section for Python projects (sync = install, entry points run). */

defineProps<{
  installRunning: boolean
}>()

const emit = defineEmits<{
  (e: 'install'): void
}>()
</script>

<template>
  <p class="section-hint">
    Python 项目 · uv；任务见下方列表（uv sync 安装依赖到 .venv、入口命令直接运行）；未检测到 uv 时会提示安装
  </p>
  <button
    class="install-btn"
    :class="{ running: installRunning }"
    title="创建/更新 .venv 并安装依赖（uv sync）"
    @click="emit('install')"
  >
    {{ installRunning ? '停止 sync' : 'uv sync · 安装依赖' }}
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
