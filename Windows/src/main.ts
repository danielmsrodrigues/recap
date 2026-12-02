import "./estilo.css";
import { escolherApi } from "./api";
import { montar } from "./app";

void escolherApi().then((api) => montar(document.getElementById("app")!, api));
