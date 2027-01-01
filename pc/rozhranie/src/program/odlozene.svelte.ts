const NESKOR = 500
/** Prepínače, ktoré sa posielajú na server: zmenu je vidieť hneď, pošle sa však až posledný stav, keď človek chvíľu neklikne.
    Kto sa hneď vráti k pôvodnému, nepošle nič. */
export class Odlozene {
  /** čo ukázať namiesto toho, čo prišlo z programu */
  #ukaz = $state<Record<string, boolean>>({})
  /** čo už odišlo; kým nepríde nový stav, je to východisko ďalšieho kliknutia */
  #poslane = new Map<string, boolean>()
  #casovace = new Map<string, ReturnType<typeof setTimeout>>()
  je(id: string, zProgramu: boolean) { return this.#ukaz[id] ?? zProgramu }
  prepni(id: string, zProgramu: boolean, posli: (ano: boolean) => Promise<unknown>) {
    const ano = !this.je(id, zProgramu), bolo = this.#poslane.get(id) ?? zProgramu
    clearTimeout(this.#casovace.get(id))
    this.#casovace.delete(id)
    if (ano === zProgramu && ano === bolo) { delete this.#ukaz[id]; return }
    this.#ukaz[id] = ano
    if (ano !== bolo) this.#casovace.set(id, setTimeout(() => void this.#posli(id, ano, posli), NESKOR))
  }
  async #posli(id: string, ano: boolean, posli: (ano: boolean) => Promise<unknown>) {
    this.#casovace.delete(id)
    this.#poslane.set(id, ano)
    try { await posli(ano) } catch { /* chybu ukáže ten, kto posiela */ }
    /* Stránka si medzitým vypýta nový stav; potom už platí ten. */
    setTimeout(() => { if (this.#poslane.get(id) !== ano) return; this.#poslane.delete(id); if (!this.#casovace.has(id)) delete this.#ukaz[id] }, 1500)
  }
}
