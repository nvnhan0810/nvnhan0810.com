import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'
import TimedTranscriptList from '@/Components/media/TimedTranscriptList.vue'

const SEGMENTS = [
  { start: 0, end: 65, text: 'First line' },
  { start: 65, end: 70, text: 'Second line' },
  { start: 130, end: 140, text: 'Third line' },
]
const TIMES = ['0:00', '1:05', '2:10']

function at<T>(items: readonly T[], index: number): T {
  const item = items[index]
  if (item === undefined) throw new Error(`Missing item at index ${index}`)
  return item
}

function mountList(activeIndex = -1, segments = SEGMENTS) {
  return mount(TimedTranscriptList, { props: { segments, activeIndex } })
}

describe('TimedTranscriptList selectable text', () => {
  it('renders one line per segment with index, text and m:ss time', () => {
    const lines = mountList().findAll('.transcript-timed-line')
    expect(lines).toHaveLength(3)
    lines.forEach((line, index) => {
      expect(line.attributes('data-segment-index')).toBe(String(index))
      expect(line.text()).toContain(at(SEGMENTS, index).text)
      expect(line.text()).toContain(at(TIMES, index))
    })
  })

  it('keeps lines and text out of buttons', () => {
    const wrapper = mountList()
    for (const sel of ['.transcript-timed-line', '.transcript-timed-text']) {
      for (const el of wrapper.findAll(sel)) {
        expect(el.element.tagName).not.toBe('BUTTON')
        expect(el.element.closest('button')).toBeNull()
      }
    }
  })

  it('has exactly one seek button per line, at the end, with a time aria-label', () => {
    const wrapper = mountList()
    wrapper.findAll('.transcript-timed-line').forEach((line, index) => {
      expect(line.findAll('button')).toHaveLength(1)
      const button = line.find('button.transcript-timed-seek')
      expect(button.exists()).toBe(true)
      expect(line.element.lastElementChild).toBe(button.element)
      expect(button.attributes('aria-label')).toContain(at(TIMES, index))
    })
    expect(
      at(wrapper.findAll('button.transcript-timed-seek'), 1).attributes(
        'aria-label',
      ),
    ).toBe('Nhảy tới 1:05')
  })

  it('emits seek once with segment.start when the button is clicked', async () => {
    const wrapper = mountList()
    await at(wrapper.findAll('button.transcript-timed-seek'), 1).trigger(
      'click',
    )
    expect(wrapper.emitted('seek')).toEqual([[65]])
  })

  it('does not emit seek when clicking text, time or line', async () => {
    const wrapper = mountList()
    const line = wrapper.find('.transcript-timed-line')
    await line.find('.transcript-timed-text').trigger('click')
    await line.find('.transcript-timed-time').trigger('click')
    await line.trigger('click')
    expect(wrapper.emitted('seek')).toBeUndefined()
  })

  it('marks only the active line with is-active', () => {
    const lines = mountList(1).findAll('.transcript-timed-line')
    expect(lines.map((l) => l.classes('is-active'))).toEqual([
      false,
      true,
      false,
    ])
  })

  it('has no active line when activeIndex is -1', () => {
    expect(mountList(-1).findAll('.is-active')).toHaveLength(0)
  })

  it('renders an empty list container with no lines', () => {
    const wrapper = mountList(-1, [])
    expect(wrapper.find('[role="list"]').exists()).toBe(true)
    expect(wrapper.findAll('.transcript-timed-line')).toHaveLength(0)
  })
})
