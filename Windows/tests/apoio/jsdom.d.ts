// O jsdom não traz tipos, e só os testes o usam assim.
declare module "jsdom" {
  export class JSDOM {
    constructor(html: string, opcoes?: object);
    readonly window: any;
  }
}
