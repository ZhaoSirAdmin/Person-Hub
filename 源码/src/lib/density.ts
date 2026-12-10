export type Density = 'compact' | 'normal' | 'wide'

/** 只用一个数判档：screen.availWidth（逻辑像素，已扣任务栏、已含缩放折算） */
export function currentDensity(): Density {
  const w = window.screen?.availWidth ?? 1920
  return w < 1440 ? 'compact' : w > 2000 ? 'wide' : 'normal'
}

export function applyDensity(): Density {
  const d = currentDensity()
  document.documentElement.dataset.density = d
  return d
}

/** 拔副屏 / 切投影后重算（窗口 resize 不重算密度） */
export function watchDensity(onChange: (d: Density) => void) {
  let last = currentDensity()
  const tick = () => {
    const d = currentDensity()
    if (d !== last) {
      last = d
      document.documentElement.dataset.density = d
      onChange(d)
    }
  }
  window.addEventListener('resize', tick)
  const mq = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`)
  mq.addEventListener?.('change', tick)
  return () => {
    window.removeEventListener('resize', tick)
    mq.removeEventListener?.('change', tick)
  }
}
