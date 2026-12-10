<script setup lang="ts">
/**
 * 对话框外壳：标题 + 内容 + 底栏。
 *
 * 从「主窗口里的浮层」改成「独立小窗的窗框」以后，这个组件的 API 没变，
 * 各弹窗（新增人员 / 确认删除 / 规范命名 …）里面一行都不用动。
 * 宽度不再由这里定：窗口尺寸是主窗按内容挑好、交给 Rust 设的。
 */
import WindowShell from './WindowShell.vue'

withDefaults(defineProps<{ title: string; closable?: boolean }>(), { closable: true })
const emit = defineEmits<{ close: [] }>()
</script>

<template>
  <WindowShell :title="title" :closable="closable" @close="emit('close')">
    <slot />
    <template v-if="$slots.footer" #footer>
      <slot name="footer" />
    </template>
  </WindowShell>
</template>
