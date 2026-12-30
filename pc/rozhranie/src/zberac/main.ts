import { mount } from 'svelte'
import App from './App.svelte'
import '../styly/pisma.css'
import '../styly/tokeny.css'
import '../styly/zaklad.css'
import './zberac.css'

export default mount(App, { target: document.getElementById('app')! })
