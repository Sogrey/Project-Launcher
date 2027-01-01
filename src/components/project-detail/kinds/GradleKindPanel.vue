<script setup lang="ts">
/** Gradle tool section for Java/Gradle projects (dependencies = install). */

defineProps<{
  installRunning: boolean
}>()

const emit = defineEmits<{
  (e: 'install'): void
}>()
</script>

<template>
  <p class="section-hint">
    Java · Gradle 项目；所有任务通过项目自带 gradlew 包装器执行，不依赖全局 Gradle（Spring Boot 工程提供 bootRun，application 插件工程提供 run；build / test 为编译类会限流排队）；缺失 gradlew 时会提示生成
  </p>
  <button
    class="install-btn"
    :class="{ running: installRunning }"
    title="解析并下载依赖（gradlew dependencies）"
    @click="emit('install')"
  >
    {{ installRunning ? '停止下载' : 'gradlew dependencies · 下载依赖' }}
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
  background: rgba(78, 203, 143, 0.14);
  color: #4ecb8f;
  border: 1px solid rgba(78, 203, 143, 0.38);
  border-radius: 6px;
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
  font-family: inherit;
}

.install-btn:hover {
  background: rgba(78, 203, 143, 0.24);
}

.install-btn.running {
  background: rgba(251, 113, 133, 0.18);
  color: #fb7185;
  border-color: rgba(251, 113, 133, 0.4);
}
</style>
