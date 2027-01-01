<script setup lang="ts">
/** Package manager selection + install button for Node projects. */
import type { PackageManager } from '@/stores/project'

defineProps<{
  packageManager: PackageManager
  installRunning: boolean
}>()

const emit = defineEmits<{
  (e: 'update:packageManager', pm: PackageManager): void
  (e: 'install'): void
}>()

function onPmChange(event: Event) {
  emit('update:packageManager', (event.target as HTMLSelectElement).value as PackageManager)
}
</script>

<template>
  <p class="section-hint">优先读取 package.json 的 packageManager；否则看锁文件；都没有则默认 npm</p>
  <div class="pm-selector">
    <select
      :value="packageManager"
      class="pm-select-native"
      @change="onPmChange"
    >
      <option value="npm">npm</option>
      <option value="pnpm">pnpm</option>
      <option value="yarn">yarn</option>
    </select>
  </div>
  <button
    class="install-btn"
    :class="{ running: installRunning }"
    @click="emit('install')"
  >
    {{ installRunning ? '停止安装' : `${packageManager} install` }}
  </button>
</template>

<style scoped>
.section-hint {
  font-size: 12px;
  color: rgba(186, 210, 240, 0.45);
  margin: -4px 0 12px;
}

.pm-selector {
  margin-bottom: 10px;
}

.pm-select-native {
  width: 100%;
  padding: 8px 12px;
  background: rgba(12, 22, 40, 0.8);
  border: 1px solid rgba(56, 189, 248, 0.22);
  border-radius: 6px;
  color: #e8f1ff;
  font-size: 14px;
  font-family: inherit;
  color-scheme: dark;
}

.pm-select-native option {
  background-color: #0b1220;
  color: #e8f1ff;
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
