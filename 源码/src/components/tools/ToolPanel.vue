<script setup lang="ts">
/**
 * 工具模块的公共外壳：顶部一行标题 + 说明，下面整块内容区。
 *
 * 七个工具模块（文件扫描 / 文件夹创建 / 大纲读取 / 表名读取 / 列对比 / 分列 /
 * 换行替换）都是从 V1.0 挪过来的，结构一样：选文件 → 读 → 预览 → 复制 / 导出。
 * 容器样式跟证件处理、材料归位保持一致（absolute inset:0 盖在内容区上，
 * 最左边的「功能模块」导航始终露着）。
 */
defineProps<{
  title: string
  desc?: string
  /** 独立小窗里用：去掉顶部标题栏、收紧留白（标题条由小窗外壳自己画） */
  compact?: boolean
}>()
</script>

<template>
  <div class="tool" :class="{ compact }">
    <header v-if="!compact" class="thead">
      <div class="t">
        <b>{{ title }}</b>
        <span v-if="desc" class="d">{{ desc }}</span>
      </div>
      <div class="grow" />
      <div class="acts"><slot name="actions" /></div>
    </header>
    <div class="tbody"><slot /></div>
  </div>
</template>

<style scoped>
.tool {
  position: absolute;
  inset: 0;
  z-index: 55;
  display: flex;
  flex-direction: column;
  background: var(--bg);
}
.thead {
  flex: none;
  display: flex;
  align-items: center;
  gap: 10px;
  min-height: calc(var(--titlebar-h) + 8px);
  padding: 6px var(--pad);
  border-bottom: 1px solid var(--border);
  background: var(--panel);
}
.thead .t {
  display: flex;
  align-items: baseline;
  gap: 10px;
  min-width: 0;
}
.thead b {
  font-size: 14px;
  white-space: nowrap;
}
.thead .d {
  font-size: var(--fs-sm);
  color: var(--text-dim);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.grow {
  flex: 1;
}
.acts {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
}
.tbody {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: var(--pad);
  overflow: auto;
}

/* 小窗里：整个页面就是内容区，收紧留白；层级比外壳标题条低一点 */
.tool.compact {
  position: absolute;
  inset: 0;
  z-index: 1;
}
.tool.compact .tbody {
  gap: 8px;
  padding: 10px;
}
</style>
