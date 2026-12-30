import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
import ClassifyWordsPage from '../presentation/pages/ClassifyWordsPage.vue'

vi.mock('../../../app/services', () => ({
  session: {
    settings: { baseUrl: 'https://api.example.test' },
    accessToken: async () => 'test-token',
  },
}))
vi.mock('../../../legacy/application/navigation', () => ({
  Head: defineComponent({ render: () => null }),
}))
vi.mock('../../../legacy/presentation/Layouts/AppLayout.vue', () => ({
  default: defineComponent({ template: '<main><slot /></main>' }),
}))

const listPath = '/foreign/vocabularies/unclassified?limit=50'
const savePath = '/foreign/vocabularies/classify'
const words = [
  { kind: 'word', id: 17, word: 'passport' },
  { kind: 'phrase', id: 29, word: 'check in' },
]
const total = 73
const emptyList = { items: [], total: 0 }
const classification = { topic: 'travel', level: 'easy' }
const pastedJson = JSON.stringify(
  words.map(({ kind, word }) => ({
    kind,
    word,
    ...classification,
  })),
)
const fetchMock = vi.fn<typeof fetch>()
const saveRequest = vi.fn<(body: unknown) => Response>()

enableAutoUnmount(afterEach)
afterEach(() => vi.unstubAllGlobals())

beforeEach(() => {
  saveRequest.mockReset()
  saveRequest.mockImplementation(() => Response.json({ updated: words.length }))
  fetchMock.mockReset()
  let list = { items: words, total }
  fetchMock.mockImplementation(async (input, init) => {
    const request = new Request(input, init)
    const url = new URL(request.url)
    const path = url.pathname + url.search
    if (request.method === 'GET' && path === listPath)
      return Response.json(list)
    if (request.method === 'POST' && path === savePath) {
      const body: unknown = await request.json()
      const response = saveRequest(body)
      if (response.ok) list = emptyList
      return response
    }
    throw new Error(`Unexpected request: ${request.method} ${path}`)
  })
  vi.stubGlobal('fetch', fetchMock)
})

async function mountPage() {
  const wrapper = mount(ClassifyWordsPage, {
    attachTo: document.body,
    global: { stubs: { RouterLink: true } },
  })
  await flushPromises()
  return wrapper
}

async function pasteAndSave(
  wrapper: Awaited<ReturnType<typeof mountPage>>,
  json: string,
) {
  await wrapper.get('textarea').setValue(json)
  const save = wrapper
    .findAll('button')
    .find((button) => button.text() === 'Save topics')
  if (!save) throw new Error('Expected a Save topics button')
  await save.trigger('click')
  await flushPromises()
}

describe('/topics/classify', () => {
  it('loads up to 50 unclassified entries and shows the server total', async () => {
    const wrapper = await mountPage()
    expect(fetchMock).toHaveBeenCalledWith(
      expect.stringMatching(/\/vocabularies\/unclassified\?limit=50$/),
      expect.anything(),
    )
    for (const { word } of words) expect(wrapper.text()).toContain(word)
    expect(wrapper.text()).toMatch(new RegExp(`\\b${total}\\b`))
  })

  it('posts the matched IDs and reloads the list after saving', async () => {
    const wrapper = await mountPage()
    await pasteAndSave(wrapper, pastedJson)
    expect(saveRequest).toHaveBeenCalledExactlyOnceWith({
      items: words.map(({ kind, id }) => ({ kind, id, ...classification })),
    })
    expect(
      fetchMock.mock.calls.map(
        ([input]) =>
          new URL(String(input)).pathname + new URL(String(input)).search,
      ),
    ).toEqual([listPath, savePath, listPath])
    expect(wrapper.text()).toContain('All words are classified')
  })

  it('shows an error for invalid JSON without posting it', async () => {
    const wrapper = await mountPage()
    await pasteAndSave(wrapper, '{')
    expect(wrapper.text()).toContain('Invalid JSON')
    expect(saveRequest).not.toHaveBeenCalled()
    expect(fetchMock).toHaveBeenCalledTimes(1)
  })

  it('shows the failed save and keeps pasted JSON available for retry', async () => {
    saveRequest.mockReturnValueOnce(
      Response.json({ error: 'classification_save_failed' }, { status: 500 }),
    )
    const wrapper = await mountPage()
    await pasteAndSave(wrapper, pastedJson)
    expect(saveRequest).toHaveBeenCalledTimes(1)
    expect(wrapper.text()).toMatch(/failed|error|could not|unable/i)
    expect(wrapper.get('textarea').element.value).toBe(pastedJson)
  })

  it('shows the empty state when the initial list is empty', async () => {
    fetchMock.mockResolvedValueOnce(Response.json(emptyList))
    const wrapper = await mountPage()
    expect(wrapper.text()).toContain('All words are classified')
  })
})
